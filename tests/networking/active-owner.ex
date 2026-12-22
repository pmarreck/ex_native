# How active TCP sockets change hands, and what their owners learn about the end
# of their connections.
defmodule NativeActiveOwner do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    gen_server()
    handover()
    refused()
    after_the_end()
    owner_exits()
    ends()
    another_mode()
    end_found_by_read()
    end_after_passive()
    resets()
    resets_found_by_send()
    sends_after_the_end()
    after_shutdown()
    send_timeouts()
    closes()
    show_econnreset()
  end

  defp gen_server do
    IO.puts("GenServer")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {:ok, handler} = GenServer.start(NativeActiveOwner.Handler, self())
    :ok = :gen_tcp.controlling_process(accepted, handler)
    GenServer.cast(handler, {:ready, accepted})

    for request <- ["one", "two", "three"] do
      :ok = :gen_tcp.send(client, request)
      IO.inspect(:gen_tcp.recv(client, byte_size(request), @timeout))
    end

    IO.inspect(GenServer.call(handler, :count))
    down = Process.monitor(handler)
    :ok = :gen_tcp.close(client)
    IO.inspect(await(down))
    IO.inspect(receive(do: ({:handled, count} -> count)))
  end

  # The data that the first owner has not taken moves along, and so does the end.
  # Its other messages stay.
  defp handover do
    IO.puts("handover")

    for mode <- [true, :once, 3] do
      {_listener, client, accepted} = connection()
      {owner, down} = owner()
      :ok = :inet.setopts(client, active: mode)
      :ok = :gen_tcp.send(accepted, "one")
      wait_for_data(client, mode)
      send(self(), :mine)
      send(self(), {:tcp_passive, client})
      send(self(), {:tcp_error, client, :mine})
      send(self(), {:tcp, client, "forged"})
      send(Process.alias(), {:tcp, client, "by alias"})
      send(self(), {:tcp, accepted, "of another"})
      IO.inspect(:gen_tcp.controlling_process(client, owner))
      IO.inspect(mode(client))
      IO.inspect(received(client))
      IO.inspect(received(accepted))
      IO.inspect(receive(do: (:mine -> :mine)))
      :ok = :inet.setopts(client, active: true)
      :ok = :gen_tcp.send(accepted, "two")
      IO.inspect(ask(owner, client, 4))
      :ok = :gen_tcp.close(accepted)
      IO.inspect(ask(owner, client, 1))
      IO.inspect(received(client))
      send(owner, :stop)
      IO.inspect(await(down))
    end

    # It stays passive until the new owner asks, and any process may do that.
    {_listener, client, accepted} = connection()
    {owner, _down} = owner()
    :ok = :gen_tcp.controlling_process(client, owner)
    :ok = :gen_tcp.send(accepted, "waits")
    IO.inspect(mode(client))
    :ok = :inet.setopts(client, active: 1)
    IO.inspect(ask(owner, client, 2))
    IO.inspect(received(client))
  end

  # Whoever the socket cannot go to leaves it passive.
  defp refused do
    IO.puts("refused")

    for mode <- [true, false, 3] do
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, active: mode)
      :ok = :gen_tcp.send(accepted, "lost")
      wait_for_data(client, mode)
      IO.inspect(:gen_tcp.controlling_process(client, self()))
      IO.inspect(mode(client))
      IO.inspect(:gen_tcp.controlling_process(client, dead()))
      IO.inspect(mode(client))
      {other, down} = spawn_monitor(fn -> not_owner(client) end)
      IO.inspect(await(down))
      IO.inspect(other == self())
      :ok = :gen_tcp.send(accepted, " and found")
      :ok = :inet.setopts(client, active: false)
      _lost = received(client)
      :ok = :gen_tcp.shutdown(accepted, :write)
      IO.inspect(ends_with?(client, "found"))
    end
  end

  defp not_owner(socket), do: IO.inspect(:gen_tcp.controlling_process(socket, self()))

  defp ends_with?(socket, text) do
    case :gen_tcp.recv(socket, 0, @timeout) do
      {:ok, data} -> String.ends_with?(data, text)
      _ -> false
    end
  end

  # An owner that knows of the end keeps the socket, but not that knowledge.
  defp after_the_end do
    IO.puts("after the end")

    for closes <- [true, false] do
      {_listener, client, accepted} = connection()
      {owner, _down} = owner()
      :ok = :inet.setopts(client, active: true, exit_on_close: closes)
      :ok = :gen_tcp.shutdown(accepted, :write)
      IO.inspect(next(client))
      send(self(), {:tcp_closed, client})
      IO.inspect(:gen_tcp.controlling_process(client, owner))
      IO.inspect(mode(client))
      IO.inspect(received(client))
      send(owner, :flush)
      IO.inspect(:gen_tcp.controlling_process(client, owner))
      IO.inspect(received(client))
      IO.inspect(:gen_tcp.close(client))
    end
  end

  defp owner_exits do
    IO.puts("owner exits")
    {_listener, client, accepted} = connection()
    {owner, down} = owner()
    :ok = :inet.setopts(client, active: true)
    :ok = :gen_tcp.controlling_process(client, owner)
    :ok = :gen_tcp.send(accepted, "x")
    IO.inspect(ask(owner, client, 1))
    send(owner, :stop)
    IO.inspect(await(down))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(received(client))

    # Nobody gets a message of a socket that another process closed.
    {_listener, client, accepted} = connection()
    :ok = :inet.setopts(client, active: true)
    {_process, down} = spawn_monitor(fn -> :ok = :gen_tcp.close(client) end)
    IO.inspect(await(down))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect({mode(client), received(client)})
  end

  # The end is not one of the messages that count.
  defp ends do
    IO.puts("ends")

    for mode <- [true, 1, 5], closes <- [true, false] do
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, active: mode, exit_on_close: closes)
      :ok = :gen_tcp.shutdown(accepted, :write)
      IO.inspect({mode, closes, next(client), mode(client), open?(client)})
      IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      # The same mode again changes nothing, and the owner knows already.
      IO.inspect({:inet.setopts(client, active: mode), mode(client), received(client)})
      IO.inspect({:inet.setopts(client, active: :once), mode(client), received(client)})
      IO.inspect(:gen_tcp.send(client, "still open"))

      unless closes do
        IO.inspect(:gen_tcp.recv(accepted, 10, @timeout))
        :ok = :inet.setopts(client, active: false)
        IO.inspect(:gen_tcp.recv(client, 0, @timeout))
        # The option counts when the socket finds the end again.
        IO.inspect(:inet.setopts(client, exit_on_close: true))
        IO.inspect(open?(client))
        IO.inspect({:inet.setopts(client, active: :once), mode(client), received(client)})
      else
        :ok
      end
    end
  end

  # Only another mode makes an active socket look for the end again, which closes
  # it if the program has set :exit_on_close by then.
  defp another_mode do
    IO.puts("another mode")

    for {first, second} <- [{true, :once}, {:once, true}, {3, :once}] do
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, active: first, exit_on_close: false)
      :ok = :gen_tcp.shutdown(accepted, :write)
      IO.inspect(next(client))
      IO.inspect(:inet.setopts(client, active: first, exit_on_close: true))
      IO.inspect({mode(client), open?(client)})
      :ok = :inet.setopts(client, active: second)
      until_closed(client, open?(client))
      IO.inspect({mode(client), received(client)})
    end
  end

  defp until_closed(_socket, false), do: :ok
  defp until_closed(socket, true), do: until_closed(socket, open?(socket))

  # A socket that becomes active after a read has found the end tells its owner.
  defp end_found_by_read do
    IO.puts("end found by a read")

    for mode <- [true, :once, 5, 0, false], closes <- [true, false] do
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, exit_on_close: closes)
      :ok = :gen_tcp.shutdown(accepted, :write)
      IO.inspect({mode, closes, :gen_tcp.recv(client, 0, @timeout)})
      IO.inspect(:inet.setopts(client, active: mode))
      if mode == false, do: :ok, else: IO.inspect(next(client))
      IO.inspect({mode(client), open?(client), received(client)})
      IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    end
  end

  defp end_after_passive do
    IO.puts("end after passive")
    {_listener, client, accepted} = connection()
    :ok = :inet.setopts(client, active: :once)
    :ok = :gen_tcp.send(accepted, "last")
    :ok = :gen_tcp.close(accepted)
    IO.inspect(next(client))
    IO.inspect({mode(client), open?(client), received(client)})
    :ok = :inet.setopts(client, active: :once)
    IO.inspect(next(client))
    IO.inspect({mode(client), open?(client), received(client)})
  end

  # Only a program that asks for it can tell a reset from another end.
  defp resets do
    IO.puts("resets")

    for shows <- [true, false], mode <- [true, false, :once, 2], closes <- [true, false] do
      {_listener, client, accepted} = connection()
      options = [exit_on_close: closes]
      IO.inspect({[show: shows, mode: mode] ++ options, shows(client)})
      :ok = :inet.setopts(client, show_econnreset: shows, exit_on_close: closes)
      :ok = :inet.setopts(client, active: mode)
      reset(accepted)
      first(client, mode)
      IO.inspect({mode(client), open?(client)})
      for _read <- 1..2, do: IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      for _send <- 1..2, do: IO.inspect(:gen_tcp.send(client, "x"))
      for _read <- 1..2, do: IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      IO.inspect({mode(client), open?(client), received(client)})
      IO.inspect({:inet.setopts(client, active: :once), received(client), mode(client)})
    end
  end

  defp first(client, false), do: IO.inspect(:gen_tcp.recv(client, 0, @timeout))

  defp first(client, _mode), do: IO.inspect(both(client, next(client)))
  defp both(client, {:tcp_error, reason}), do: {reason, next(client)}
  defp both(_client, message), do: message

  defp resets_found_by_send do
    IO.puts("resets found by a send")

    for shows <- [true, false], mode <- [true, false, 2], closes <- [true, false] do
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, show_econnreset: shows, exit_on_close: closes)
      reset(accepted)
      IO.inspect({shows, mode, closes, failed_send(client)})
      IO.inspect({:inet.setopts(client, active: mode), received(client)})
      IO.inspect({mode(client), open?(client)})
      IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      IO.inspect(:gen_tcp.send(client, "x"))
      IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      IO.inspect({received(client), mode(client)})
    end
  end

  defp sends_after_the_end do
    IO.puts("sends after the end")

    for shows <- [true, false], closes <- [true, false] do
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, show_econnreset: shows, exit_on_close: closes, active: true)
      :ok = :gen_tcp.shutdown(accepted, :write)
      IO.inspect(next(client))
      :ok = :gen_tcp.close(accepted)
      # The first one arrives, and the reply to it is a reset.
      IO.inspect({shows, closes, failed_send(client)})
      IO.inspect(:gen_tcp.send(client, "x"))
      IO.inspect(received(client))
      IO.inspect({mode(client), open?(client), :inet.setopts(client, active: false)})
      IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      IO.inspect(:gen_tcp.send(client, "x"))
    end
  end

  defp after_shutdown do
    IO.puts("after shutdown")

    for shows <- [true, false], mode <- [true, false] do
      {_listener, client, _accepted} = connection()
      :ok = :inet.setopts(client, show_econnreset: shows, active: mode)
      :ok = :gen_tcp.shutdown(client, :write)
      IO.inspect({shows, mode, :gen_tcp.send(client, "x"), :gen_tcp.send(client, "x")})
      IO.inspect({received(client), mode(client), :gen_tcp.recv(client, 0, @timeout)})
    end
  end

  defp send_timeouts do
    IO.puts("send timeouts")
    data = :binary.copy("0123456789abcdef", 65_536)

    for mode <- [true, false], closes <- [true, false] do
      {_listener, client, _accepted} = connection()
      :ok = :inet.setopts(client, send_timeout: 20, send_timeout_close: true)
      :ok = :inet.setopts(client, active: mode, exit_on_close: closes)
      failed = Enum.find(1..1_000, 0, fn _number -> :gen_tcp.send(client, data) != :ok end)
      IO.inspect({mode, closes, failed > 0, received(client), mode(client), open?(client)})
      IO.inspect({:gen_tcp.recv(client, 0, @timeout), :gen_tcp.send(client, "x")})
      IO.inspect({:inet.setopts(client, active: :once), received(client), mode(client)})
    end
  end

  # The process that closes a socket forgets that its connection had ended.
  defp closes do
    IO.puts("closes")

    for closes <- [true, false] do
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, active: 2, exit_on_close: closes)
      :ok = :gen_tcp.send(accepted, "last")
      IO.inspect(next(client))
      :ok = :gen_tcp.shutdown(accepted, :write)
      IO.inspect(next(client))
      send(self(), {:tcp_closed, client})
      send(self(), {:tcp_closed, accepted})
      send(self(), {:tcp, client, "stays"})
      IO.inspect(:gen_tcp.close(client))
      IO.inspect({received(client), received(accepted)})
      send(self(), {:tcp_closed, client})
      send(self(), {:tcp_closed, client})
      IO.inspect(:gen_tcp.close(client))
      IO.inspect(received(client))
    end
  end

  defp show_econnreset do
    IO.puts("show_econnreset")
    {:ok, shows} = :gen_tcp.listen(0, [:binary, active: false, show_econnreset: true])
    {:ok, port} = :inet.port(shows)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, show_econnreset: false])
    {:ok, accepted} = :gen_tcp.accept(shows, @timeout)
    IO.inspect({shows(shows), shows(client), shows(accepted)})

    for value <- [true, false, :yes, 1] do
      IO.inspect({value, :inet.setopts(client, show_econnreset: value), shows(client)})
    end

    {:ok, datagrams} = :gen_udp.open(0, [:binary, active: false])
    IO.inspect({:inet.setopts(datagrams, show_econnreset: true), shows(datagrams)})
    IO.inspect(:inet.setopts(datagrams, show_econnreset: 1))
  end

  defp shows(socket), do: :inet.getopts(socket, [:show_econnreset])

  # The peer finds a reset instead of an end.
  defp reset(socket) do
    :ok = :inet.setopts(socket, linger: {true, 0})
    :ok = :gen_tcp.close(socket)
  end

  # What the first send that does not work reports.
  defp failed_send(socket), do: failed_send(socket, :ok)
  defp failed_send(socket, :ok), do: failed_send(socket, :gen_tcp.send(socket, "x"))
  defp failed_send(_socket, failed), do: failed

  # Returns once the next message of an active socket is there, and leaves it.
  defp wait_for_data(_socket, false), do: :ok

  defp wait_for_data(socket, _mode) do
    receive do
      {:tcp, ^socket, data} -> send(self(), {:tcp, socket, data})
    end

    :ok
  end

  # A process that tells what a socket sends it.
  defp owner do
    main = self()
    spawn_monitor(fn -> owner(main) end)
  end

  defp owner(main) do
    receive do
      {:next, socket, count} ->
        send(main, {:owner_got, for(_message <- 1..count, do: next(socket))})
        owner(main)

      :flush ->
        owner(main)

      :stop ->
        :ok
    end
  end

  defp ask(owner, socket, count) do
    send(owner, {:next, socket, count})
    receive(do: ({:owner_got, messages} -> messages))
  end

  defp dead do
    {process, down} = spawn_monitor(fn -> :ok end)
    :normal = await(down)
    process
  end

  defp await(monitor) do
    receive do
      {:DOWN, ^monitor, :process, _process, reason} -> reason
    end
  end

  # The next message of a socket, without the socket.
  defp next(socket) do
    receive do
      {:tcp, ^socket, data} -> {:tcp, data}
      {:tcp_passive, ^socket} -> :tcp_passive
      {:tcp_closed, ^socket} -> :tcp_closed
      {:tcp_error, ^socket, reason} -> {:tcp_error, reason}
    after
      @timeout -> :nothing
    end
  end

  # The messages that a socket has sent already.
  defp received(socket) do
    receive do
      {tag, ^socket, content} -> [{tag, content} | received(socket)]
      {tag, ^socket} -> [{tag, nil} | received(socket)]
    after
      0 -> []
    end
  end

  defp open?(socket), do: match?({:ok, _port}, :inet.port(socket))
  defp mode(socket), do: mode_of(:inet.getopts(socket, [:active]))
  defp mode_of({:ok, [active: mode]}), do: {:ok, mode}
  defp mode_of({:error, reason}), do: {:error, reason}

  # A client and a server that are passive.
  defp connection do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {listener, client, accepted}
  end
end

# Handles a connection as the processes of web servers do.
defmodule NativeActiveOwner.Handler do
  use GenServer

  def init(owner), do: {:ok, {owner, 0}}

  def handle_cast({:ready, socket}, state) do
    :ok = :inet.setopts(socket, active: :once)
    {:noreply, state}
  end

  def handle_call(:count, _from, {owner, count}), do: {:reply, count, {owner, count}}

  def handle_info({:tcp, socket, data}, {owner, count}) do
    :ok = :gen_tcp.send(socket, String.upcase(data))
    :ok = :inet.setopts(socket, active: :once)
    {:noreply, {owner, count + 1}}
  end

  def handle_info({:tcp_closed, _socket}, state), do: {:stop, :normal, state}
  def handle_info(_message, state), do: {:noreply, state}

  def terminate(_reason, {owner, count}) do
    send(owner, {:handled, count})
    :ok
  end
end
