# UDP sockets that send the packets that they receive to their owner as
# messages, over IPv4 and IPv6.
defmodule NativeActiveUdp do
  @ip {127, 0, 0, 1}
  @ip6 {0, 0, 0, 0, 0, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    IO.puts("IPv4")
    {:ok, sender} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
    {:ok, unsaid} = :gen_udp.open(0, [:binary, ip: @ip])
    socket(sender, unsaid, @ip)
    IO.puts("IPv6")
    {:ok, sender6} = :gen_udp.open(0, [:inet6, :binary, active: false, ip: @ip6])
    {:ok, unsaid6} = :gen_udp.open(0, [:inet6, :binary, ip: @ip6])
    socket(sender6, unsaid6, @ip6)
    given(sender)
    echo()
    switches(sender)
    values()
    either_family(sender, sender6)
    server()
    closes(sender)
    owner_exits(sender)
    reads_of_others(sender)
    ports()
  end

  # Diagnosed for the options.
  def unknown_mode, do: :gen_udp.open(0, [:binary, active: :twice])
  def small_count, do: :gen_udp.open(0, [:binary, active: -32_769])

  defp socket(sender, socket, ip) do
    {:ok, port} = :inet.port(socket)
    {:ok, from} = :inet.port(sender)
    transmit = fn data -> :ok = :gen_udp.send(sender, ip, port, data) end
    IO.inspect(mode(socket))
    for data <- ["one", "", :binary.copy("x", 9_000)], do: transmit.(data)
    IO.inspect(next(socket, ip, from))
    IO.inspect(next(socket, ip, from))
    IO.inspect(next(socket, ip, from) == {:udp, :binary.copy("x", 9_000)})
    IO.inspect(:gen_udp.recv(socket, 0))
    IO.inspect(:gen_udp.recv(socket, 0, 0))
    IO.inspect(:gen_udp.recv(socket, -1, @timeout))

    # Once, and a read of what comes after it.
    :ok = :inet.setopts(socket, active: false)
    IO.inspect(:gen_udp.recv(socket, 0, 0))
    :ok = :inet.setopts(socket, active: :once)
    transmit.("first")
    transmit.("second")
    IO.inspect(next(socket, ip, from))
    IO.inspect({mode(socket), received(socket)})
    IO.inspect(:gen_udp.recv(socket, 0, @timeout) == {:ok, {ip, from, "second"}})

    # A number of times.
    :ok = :inet.setopts(socket, active: 2)

    for number <- 1..3 do
      transmit.("number #{number}")
      IO.inspect(next(socket, ip, from))
      IO.inspect(mode(socket))
    end

    IO.inspect(:gen_udp.recv(socket, 0, @timeout) == {:ok, {ip, from, "number 3"}})

    # Packets that were there before, of which the buffer cuts off the rest.
    transmit.("abcdef")
    transmit.("ghi")
    :ok = :inet.setopts(socket, buffer: 4, active: 1)
    for _message <- 1..2, do: IO.inspect(next(socket, ip, from))
    :ok = :inet.setopts(socket, active: true)
    IO.inspect(next(socket, ip, from))

    # Those that the owner has not taken move along, and its other messages stay.
    {owner, down} = owner()
    transmit.("late")
    IO.inspect(wait_for_data(socket))
    send(self(), {:udp_passive, socket})
    send(self(), {:udp, socket, ip, from, "forged"})
    send(self(), {:udp, sender, ip, from, "of another"})
    IO.inspect(:gen_udp.controlling_process(socket, owner))
    IO.inspect({mode(socket), received(socket), received(sender)})
    transmit.("new")
    IO.inspect(ask(owner, socket, ip, from, 3))
    IO.inspect(:inet.setopts(socket, active: 1))
    transmit.("last")
    IO.inspect(ask(owner, socket, ip, from, 2))
    IO.inspect({mode(socket), received(socket)})
    send(owner, :stop)
    IO.inspect(await(down))
  end

  defp given(sender) do
    IO.puts("given")
    {:ok, from} = :inet.port(sender)
    {:ok, always} = :gen_udp.open(0, [:binary, active: true])
    {:ok, once} = :gen_udp.open(0, [:binary, active: :once])
    {:ok, twice} = :gen_udp.open(0, [:binary, active: 1, active: 2])
    {:ok, none} = :gen_udp.open(0, [:binary, active: 0])
    {:ok, negative} = :gen_udp.open(0, [:binary, active: -3])

    for {socket, messages} <- [{always, 1}, {once, 1}, {twice, 1}, {none, 0}, {negative, 0}] do
      {:ok, port} = :inet.port(socket)
      :ok = :gen_udp.send(sender, @ip, port, "x")

      if messages == 0,
        do: IO.inspect(received(socket)),
        else: IO.inspect(next(socket, @ip, from))

      IO.inspect({mode(socket), received(socket)})
    end
  end

  # Both ends are active, and each answers the other.
  defp echo do
    IO.puts("echo")
    main = self()

    {_server, down} =
      spawn_monitor(fn ->
        {:ok, socket} = :gen_udp.open(0, [:binary, ip: @ip, active: :once])
        send(main, {:port, :inet.port(socket)})
        echo(socket, 0)
      end)

    {:ok, port} = receive(do: ({:port, port} -> port))
    {:ok, socket} = :gen_udp.open(0, [:binary, ip: @ip, active: true])

    answers =
      for number <- 1..200 do
        :ok = :gen_udp.send(socket, @ip, port, Integer.to_string(number))
        next(socket, @ip, port)
      end

    IO.inspect(answers == for(number <- 1..200, do: {:udp, "re: #{number}"}))
    :ok = :gen_udp.send(socket, @ip, port, "stop")
    IO.inspect(await(down))
  end

  defp echo(socket, count) do
    receive do
      {:udp, ^socket, _ip, _port, "stop"} ->
        IO.inspect(count)
        :ok

      {:udp, ^socket, ip, port, data} ->
        :ok = :gen_udp.send(socket, ip, port, "re: " <> data)
        :ok = :inet.setopts(socket, active: :once)
        echo(socket, count + 1)
    end
  end

  # However often the mode changes before a packet arrives, it does. What the
  # runtime does for one change can overlap the next, so the time between them
  # varies.
  defp switches(sender) do
    IO.puts("switches")
    {:ok, from} = :inet.port(sender)
    {:ok, socket} = :gen_udp.open(0, [:binary, ip: @ip, active: true])
    {:ok, port} = :inet.port(socket)

    found =
      for number <- 1..4_000 do
        :ok = :inet.setopts(socket, active: false)
        :ok = :inet.setopts(socket, active: true)
        work(rem(number, 400) * 10)
        :ok = :inet.setopts(socket, active: false)
        :ok = :inet.setopts(socket, active: true)
        :ok = :gen_udp.send(sender, @ip, port, <<number::16>>)
        next(socket, @ip, from) == {:udp, <<number::16>>}
      end

    IO.inspect(Enum.uniq(found))
  end

  # Takes a little longer for each number.
  defp work(0), do: :ok
  defp work(number), do: work(number - 1)

  defp values do
    IO.puts("values")
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false])

    for value <- [
          5,
          -2,
          -3,
          0,
          32_767,
          1,
          :once,
          -1,
          true,
          2,
          false,
          40_000,
          -32_768,
          99_999_999_999_999_999_999,
          :twice,
          nil,
          "a"
        ] do
      set = :inet.setopts(socket, active: value)
      IO.inspect({value, set, mode(socket), received(socket)})
    end
  end

  # A process that does not know the family of its socket.
  defp either_family(sender, sender6) do
    IO.puts("either family")

    for {family, sender, ip} <- [{4, sender, @ip}, {6, sender6, @ip6}] do
      socket = open(family)
      {:ok, port} = :inet.port(socket)
      :ok = :inet.setopts(socket, active: :once)
      :ok = :gen_udp.send(sender, ip, port, "to #{family}")

      receive do
        {:udp, ^socket, source, _port, data} -> IO.inspect({source, data})
      end
    end
  end

  defp open(4) do
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false])
    socket
  end

  defp open(6) do
    {:ok, socket} = :gen_udp.open(0, [:inet6, :binary, active: false])
    socket
  end

  defp server do
    IO.puts("GenServer")
    {:ok, server} = GenServer.start(NativeActiveUdp.Server, {self(), @ip})
    {:ok, port} = receive(do: ({:port, port} -> port))
    {:ok, socket} = :gen_udp.open(0, [:binary, ip: @ip])
    for data <- ["a", "b", "c"], do: :ok = :gen_udp.send(socket, @ip, port, data)
    for _answer <- 1..3, do: IO.inspect(next(socket, @ip, port))
    IO.inspect(GenServer.call(server, :packets))
    IO.inspect(GenServer.stop(server))
    # Its exit closed the socket, so the port is free.
    {:ok, again} = :gen_udp.open(port, [:binary, ip: @ip, active: false])
    IO.inspect(:inet.port(again) == {:ok, port})
  end

  # What a socket has sent stays when it closes.
  defp closes(sender) do
    IO.puts("closes")
    {:ok, from} = :inet.port(sender)
    {:ok, socket} = :gen_udp.open(0, [:binary, ip: @ip])
    {:ok, port} = :inet.port(socket)
    :ok = :gen_udp.send(sender, @ip, port, "x")
    IO.inspect(wait_for_data(socket))
    IO.inspect(:gen_udp.close(socket))
    IO.inspect(received(socket))
    IO.inspect({mode(socket), :inet.setopts(socket, active: true)})
    IO.inspect(:gen_udp.recv(socket, 0, 0))

    # A port is free as soon as the call returns.
    ports =
      for _time <- 1..50 do
        {:ok, socket} = :gen_udp.open(port, [:binary, ip: @ip, active: true])
        :ok = :gen_udp.send(sender, @ip, port, "again")
        found = next(socket, @ip, from)
        :ok = :gen_udp.close(socket)
        found
      end

    IO.inspect(Enum.uniq(ports))
  end

  defp owner_exits(sender) do
    IO.puts("owner exits")
    {:ok, from} = :inet.port(sender)
    {:ok, socket} = :gen_udp.open(0, [:binary, ip: @ip, active: 3])
    {:ok, port} = :inet.port(socket)
    :ok = :gen_udp.send(sender, @ip, port, "lost")
    IO.inspect(wait_for_data(socket))
    IO.inspect(:gen_udp.controlling_process(socket, dead()))
    IO.inspect({mode(socket), received(socket)})
    {owner, down} = owner()
    :ok = :inet.setopts(socket, active: true)
    IO.inspect(:gen_udp.controlling_process(socket, owner))
    :ok = :gen_udp.send(sender, @ip, port, "found")
    IO.inspect(ask(owner, socket, @ip, from, 1))
    send(owner, :stop)
    IO.inspect(await(down))
    IO.inspect(:gen_udp.recv(socket, 0, @timeout))
  end

  # The owner gets what a read of another process was waiting for.
  defp reads_of_others(sender) do
    IO.puts("reads of others")
    {:ok, from} = :inet.port(sender)
    {:ok, socket} = :gen_udp.open(0, [:binary, ip: @ip, active: false])
    {:ok, port} = :inet.port(socket)
    main = self()

    {_reader, down} =
      spawn_monitor(fn ->
        send(main, :reads)
        send(main, {:read, read_when_free(socket, {:error, :ealready})})
      end)

    receive(do: (:reads -> :ok))
    until_busy(socket, {:error, :timeout})
    :ok = :inet.setopts(socket, active: true)
    :ok = :gen_udp.send(sender, @ip, port, "for the owner")
    IO.inspect(next(socket, @ip, from))
    :ok = :gen_udp.close(socket)
    IO.inspect(receive(do: ({:read, found} -> found)))
    IO.inspect(await(down))
  end

  defp read_when_free(socket, {:error, :ealready}) do
    read_when_free(socket, data(:gen_udp.recv(socket, 0, @timeout)))
  end

  defp read_when_free(_socket, found), do: found

  # Returns once another process waits in a read.
  defp until_busy(_socket, {:error, :ealready}), do: :ok

  defp until_busy(socket, {:error, :timeout}) do
    until_busy(socket, data(:gen_udp.recv(socket, 0, 0)))
  end

  defp data({:ok, {_ip, _port, data}}), do: {:ok, data}
  defp data({:error, reason}), do: {:error, reason}

  # Nothing listens at the first port, which is no concern of the next packet.
  defp ports do
    IO.puts("ports")
    {:ok, free} = :gen_udp.open(0, [:binary, active: false])
    {:ok, nobody} = :inet.port(free)
    :ok = :gen_udp.close(free)
    {:ok, socket} = :gen_udp.open(0, [:binary, active: true])
    {:ok, port} = :inet.port(socket)
    :ok = :gen_udp.send(socket, @ip, nobody, "lost")
    :ok = :gen_udp.send(socket, @ip, port, "to itself")
    IO.inspect(next(socket, @ip, port))
    IO.inspect(received(socket))
  end

  # The next message of a socket. The sender's address and port are only named if
  # they are not those expected.
  defp next(socket, ip, port) do
    receive do
      {:udp, ^socket, ^ip, ^port, data} -> {:udp, data}
      {:udp, ^socket, other, _port, data} -> {:udp, other, data}
      {:udp_passive, ^socket} -> :udp_passive
    after
      @timeout -> :nothing
    end
  end

  # What a socket has sent already.
  defp received(socket) do
    receive do
      {:udp, ^socket, _ip, _port, data} -> [data | received(socket)]
      {:udp_passive, ^socket} -> [:udp_passive | received(socket)]
    after
      0 -> []
    end
  end

  # Returns once a packet is there, and leaves it.
  defp wait_for_data(socket) do
    receive do
      {:udp, ^socket, ip, port, data} -> send(self(), {:udp, socket, ip, port, data})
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
      {:next, {socket, ip, port}, count} ->
        send(main, {:owner_got, for(_message <- 1..count, do: next(socket, ip, port))})
        owner(main)

      :stop ->
        :ok
    end
  end

  defp ask(owner, socket, ip, port, count) do
    send(owner, {:next, {socket, ip, port}, count})
    receive(do: ({:owner_got, messages} -> messages))
  end

  defp dead do
    {process, down} = spawn_monitor(fn -> :ok end)
    true = await(down)
    process
  end

  # Whether a process ended as it should.
  defp await(monitor) do
    receive do
      {:DOWN, ^monitor, :process, _process, reason} -> reason == :normal
    end
  end

  defp mode(socket), do: mode_of(:inet.getopts(socket, [:active]))
  defp mode_of({:ok, [active: mode]}), do: {:ok, mode}
  defp mode_of({:error, reason}), do: {:error, reason}
end

defmodule NativeActiveUdp.Server do
  use GenServer

  def init({starter, ip}) do
    {:ok, socket} = :gen_udp.open(0, [:binary, ip: ip, active: 2])
    send(starter, {:port, :inet.port(socket)})
    {:ok, {socket, []}}
  end

  def handle_call(:packets, _from, {socket, packets}) do
    {:reply, Enum.reverse(packets), {socket, packets}}
  end

  def handle_info({:udp, socket, ip, port, data}, {socket, packets}) do
    :ok = :gen_udp.send(socket, ip, port, String.upcase(data))
    {:noreply, {socket, [data | packets]}}
  end

  # It asks for more once it has taken as many as it said it would.
  def handle_info({:udp_passive, socket}, {socket, packets}) do
    :ok = :inet.setopts(socket, active: 2)
    {:noreply, {socket, ["more" | packets]}}
  end

  def handle_info(_message, state), do: {:noreply, state}
end
