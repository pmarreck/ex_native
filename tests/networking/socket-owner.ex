# Sockets that one process makes and another one goes on to own, as when a
# server's acceptor hands each connection to its handler.
defmodule NativeSocketOwner do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    server()
    handler_exit()
    many_handlers()
    IO.puts("listen")
    answers(fn -> elem(connection(), 0) end)
    IO.puts("connect")
    answers(fn -> elem(connection(), 1) end)
    IO.puts("accept")
    answers(fn -> elem(connection(), 2) end)
    round_trip()
    listener_handoff()
    after_peer_closed()
    datagrams()
    datagram_answers()
    ports()
  end

  # Diagnosed for the target process.
  def not_a_pid do
    {_listener, client, _accepted} = connection()
    :gen_tcp.controlling_process(client, :handler)
  end

  # An acceptor hands its connection over and exits, which leaves it open.
  defp server do
    IO.puts("server")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    main = self()

    acceptor =
      spawn(fn ->
        {:ok, socket} = :gen_tcp.accept(listener, @timeout)
        handler = spawn(fn -> handler(main) end)
        IO.inspect(:gen_tcp.controlling_process(socket, handler))
        # The acceptor is not the owner anymore, but the target is.
        IO.inspect(:gen_tcp.controlling_process(socket, self()))
        IO.inspect(:gen_tcp.controlling_process(socket, handler))
        send(main, {:handler, handler})
        send(handler, {:ready, socket})
      end)

    down = Process.monitor(acceptor)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])

    handler =
      receive do
        {:handler, handler} -> handler
      end

    await(down)
    IO.puts("acceptor exited")
    down = Process.monitor(handler)
    :ok = :gen_tcp.send(client, "hello")
    IO.inspect(:gen_tcp.recv(client, 5, @timeout))
    :ok = :gen_tcp.send(client, "again")
    IO.inspect(:gen_tcp.recv(client, 5, @timeout))
    :ok = :gen_tcp.shutdown(client, :write)

    receive do
      {:handled, result} -> IO.inspect(result)
    end

    await(down)
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    IO.inspect(match?({:ok, ^port}, :inet.port(listener)))
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(listener)
  end

  defp handler(main) do
    receive do
      {:ready, socket} ->
        result = echo(socket)
        IO.inspect(:gen_tcp.close(socket))
        send(main, {:handled, result})
    end
  end

  defp echo(socket) do
    case :gen_tcp.recv(socket, 0, @timeout) do
      {:ok, data} ->
        :ok = :gen_tcp.send(socket, String.upcase(data))
        echo(socket)

      _ ->
        :ended
    end
  end

  # A handler that exits without closing its connection closes it.
  defp handler_exit do
    IO.puts("handler exits")
    {listener, client, accepted} = connection()
    handler = spawn(&idle/0)
    :ok = :gen_tcp.controlling_process(accepted, handler)
    IO.inspect(:gen_tcp.recv(client, 0, 0))
    IO.inspect(:gen_tcp.send(accepted, "not the owner's"))
    IO.inspect(:gen_tcp.recv(client, 15, @timeout))
    stop(handler)
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    IO.inspect(:inet.port(accepted))
    IO.inspect(:gen_tcp.send(accepted, "closed"))
    IO.inspect(:gen_tcp.controlling_process(accepted, self()))
    # Another end that its owner's crash closes.
    {_listener, client, accepted} = connection()
    handler = spawn(&idle/0)
    :ok = :gen_tcp.controlling_process(accepted, handler)
    down = Process.monitor(handler)
    Process.exit(handler, :kill)
    await(down)
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    :ok = :gen_tcp.close(listener)
  end

  # Each of several acceptors on one listener hands over more connections than
  # it keeps.
  defp many_handlers do
    IO.puts("many handlers")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)

    acceptors =
      for _acceptor <- 1..4 do
        spawn(fn ->
          for _connection <- 1..12 do
            {:ok, socket} = :gen_tcp.accept(listener, @timeout)
            handler = spawn(&handler_of_many/0)
            :ok = :gen_tcp.controlling_process(socket, handler)
            send(handler, {:ready, socket})
          end
        end)
      end

    downs = for acceptor <- acceptors, do: Process.monitor(acceptor)

    clients =
      for number <- 1..48 do
        {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
        {number, client}
      end

    for down <- downs, do: await(down)

    replies =
      for {number, client} <- clients do
        text = Integer.to_string(number)
        :ok = :gen_tcp.send(client, text)
        {:ok, ^text} = :gen_tcp.recv(client, byte_size(text), @timeout)
        :gen_tcp.recv(client, 0, @timeout)
      end

    IO.inspect(Enum.uniq(replies))
    :ok = :gen_tcp.close(listener)
  end

  # Its exit closes the connection.
  defp handler_of_many do
    receive do
      {:ready, socket} ->
        {:ok, data} = :gen_tcp.recv(socket, 0, @timeout)
        :gen_tcp.send(socket, data)
    end
  end

  # What OTP answers for each combination of caller, owner and target.
  defp answers(make) do
    main = self()
    dead = spawn(fn -> :ok end)
    await(Process.monitor(dead))
    socket = make.()
    IO.inspect({:to_itself, :gen_tcp.controlling_process(socket, main)})
    IO.inspect({:to_dead, :gen_tcp.controlling_process(socket, dead)})
    IO.inspect({:still_owner, :gen_tcp.controlling_process(socket, main)})
    other = spawn(fn -> not_owner(socket, main, dead) end)
    await(Process.monitor(other))
    owner = spawn(&idle/0)
    IO.inspect({:to_another, :gen_tcp.controlling_process(socket, owner)})
    IO.inspect({:to_owner, :gen_tcp.controlling_process(socket, owner)})
    IO.inspect({:back, :gen_tcp.controlling_process(socket, main)})
    IO.inspect({:to_dead, :gen_tcp.controlling_process(socket, dead)})
    IO.inspect({:open, match?({:ok, _port}, :inet.port(socket))})
    stop(owner)
    IO.inspect({:owner_exited, closed_port(socket)})
    IO.inspect({:to_itself, :gen_tcp.controlling_process(socket, main)})
    IO.inspect({:to_dead, :gen_tcp.controlling_process(socket, dead)})
    IO.inspect({:close, :gen_tcp.close(socket)})
    socket = make.()
    :ok = :gen_tcp.close(socket)
    IO.inspect({:closed, :gen_tcp.controlling_process(socket, main)})
    IO.inspect({:closed, :gen_tcp.controlling_process(socket, dead)})
  end

  defp not_owner(socket, owner, dead) do
    IO.inspect({:other_to_itself, :gen_tcp.controlling_process(socket, self())})
    IO.inspect({:other_to_owner, :gen_tcp.controlling_process(socket, owner)})
    IO.inspect({:other_to_dead, :gen_tcp.controlling_process(socket, dead)})
  end

  # A process that gave a socket back does not close it by exiting.
  defp round_trip do
    IO.puts("round trip")
    {_listener, client, accepted} = connection()
    main = self()
    borrower = spawn(fn -> borrower(main) end)

    results =
      for _time <- 1..20 do
        :ok = :gen_tcp.controlling_process(accepted, borrower)
        send(borrower, {:lent, accepted})

        receive do
          {:returned, result} -> result
        end
      end

    IO.inspect(Enum.uniq(results))
    stop(borrower)
    IO.inspect(:gen_tcp.send(accepted, "back"))
    IO.inspect(:gen_tcp.recv(client, 4, @timeout))
    :ok = :gen_tcp.close(accepted)
  end

  defp borrower(owner) do
    receive do
      {:lent, socket} ->
        result = :gen_tcp.controlling_process(socket, owner)
        send(owner, {:returned, result})
        borrower(owner)

      :stop ->
        :ok
    end
  end

  # A listener changes hands too, and the connections it accepted stay with
  # the processes that accepted them.
  defp listener_handoff do
    IO.puts("listener")
    {listener, client, accepted} = connection()
    {:ok, port} = :inet.port(listener)
    owner = spawn(&idle/0)
    IO.inspect(:gen_tcp.controlling_process(listener, owner))
    {:ok, second} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, _accepted} = :gen_tcp.accept(listener, @timeout)
    waiting = self()

    acceptor =
      spawn(fn ->
        send(waiting, :accepting)
        IO.inspect(match?({:error, :closed}, :gen_tcp.accept(listener, @timeout)))
      end)

    receive do
      :accepting -> :ok
    end

    down = Process.monitor(acceptor)
    stop(owner)
    await(down)
    refused = :gen_tcp.connect(@ip, port, [:binary, active: false])
    IO.inspect(match?({:error, :econnrefused}, refused))
    IO.inspect(:gen_tcp.send(client, "still open"))
    IO.inspect(:gen_tcp.recv(accepted, 10, @timeout))
    IO.inspect(match?({:ok, _port}, :inet.port(second)))
  end

  # The end of a connection leaves its socket with an owner.
  defp after_peer_closed do
    IO.puts("after the peer closed")
    {_listener, client, accepted} = connection()
    :ok = :gen_tcp.close(client)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:inet.port(accepted))
    owner = spawn(&idle/0)
    IO.inspect(:gen_tcp.controlling_process(accepted, self()))
    IO.inspect(:gen_tcp.controlling_process(accepted, owner))
    IO.inspect(:gen_tcp.controlling_process(accepted, self()))
    IO.inspect(:inet.port(accepted))
    stop(owner)
    IO.inspect(closed_port(accepted))
    IO.inspect(:gen_tcp.controlling_process(accepted, self()))
  end

  defp datagrams do
    IO.puts("datagrams")
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(socket)
    {:ok, sender} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
    main = self()

    opener =
      spawn(fn ->
        {:ok, opened} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
        IO.inspect(:gen_udp.controlling_process(opened, main))
        send(main, {:opened, opened})
      end)

    down = Process.monitor(opener)

    opened =
      receive do
        {:opened, opened} -> opened
      end

    await(down)
    IO.inspect(:gen_udp.send(opened, @ip, port, "opener exited"))
    {:ok, {@ip, _port, data}} = :gen_udp.recv(socket, 0, @timeout)
    IO.inspect(data)
    owner = spawn(&idle/0)
    IO.inspect(:gen_udp.controlling_process(socket, owner))
    IO.inspect(:gen_udp.send(sender, @ip, port, "other owner"))
    {:ok, {@ip, _port, data}} = :gen_udp.recv(socket, 0, @timeout)
    IO.inspect(data)
    stop(owner)
    IO.inspect(closed_port(socket))
    IO.inspect(:gen_udp.recv(socket, 0, @timeout))
  end

  defp datagram_answers do
    main = self()
    dead = spawn(fn -> :ok end)
    await(Process.monitor(dead))
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false])
    IO.inspect({:to_itself, :gen_udp.controlling_process(socket, main)})
    IO.inspect({:to_dead, :gen_udp.controlling_process(socket, dead)})

    other =
      spawn(fn ->
        IO.inspect({:other_to_itself, :gen_udp.controlling_process(socket, self())})
        IO.inspect({:other_to_owner, :gen_udp.controlling_process(socket, main)})
        IO.inspect({:other_to_dead, :gen_udp.controlling_process(socket, dead)})
      end)

    await(Process.monitor(other))
    owner = spawn(&idle/0)
    IO.inspect({:to_another, :gen_udp.controlling_process(socket, owner)})
    IO.inspect({:to_owner, :gen_udp.controlling_process(socket, owner)})
    IO.inspect({:back, :gen_udp.controlling_process(socket, main)})
    stop(owner)
    IO.inspect(closed_port(socket))
    IO.inspect({:owner_exited, closed_datagram_socket(socket, main)})
    IO.inspect({:to_dead, closed_datagram_socket(socket, dead)})
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false])
    :ok = :gen_udp.close(socket)
    IO.inspect({:closed, closed_datagram_socket(socket, main)})
  end

  # Unlike for TCP, OTP raises for a socket that is closed.
  defp closed_datagram_socket(socket, target) do
    :gen_udp.controlling_process(socket, target)
  rescue
    error in MatchError -> Exception.message(error)
  end

  defp ports do
    IO.puts("ports")
    {listener, client, accepted} = connection()
    {:ok, udp} = :gen_udp.open(0, [:binary, active: false])
    {:ok, port} = :inet.port(listener)
    IO.inspect(is_integer(port) and port > 0)
    IO.inspect(:inet.port(accepted) == {:ok, port})
    IO.inspect(:inet.port(client) == {:ok, port})
    IO.inspect(match?({:ok, port} when port > 0, :inet.port(client)))
    IO.inspect(match?({:ok, port} when port > 0, :inet.port(udp)))
    :ok = :gen_tcp.close(listener)
    :ok = :gen_tcp.close(client)
    :ok = :gen_udp.close(udp)
    IO.inspect({:inet.port(listener), :inet.port(client), :inet.port(udp)})
  end

  defp connection do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {listener, client, accepted}
  end

  defp idle do
    receive do
      :stop -> :ok
    end
  end

  defp stop(process) do
    down = Process.monitor(process)
    send(process, :stop)
    await(down)
  end

  # The answer of inet.port/1 once the exit of a socket's owner has closed it.
  # OTP can tell the process that monitors the owner first.
  defp closed_port(socket) do
    case :inet.port(socket) do
      {:error, :einval} -> :einval
      _ -> closed_port(socket)
    end
  end

  defp await(monitor) do
    receive do
      {:DOWN, ^monitor, :process, _process, _reason} -> :ok
    end
  end
end
