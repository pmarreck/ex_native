# TCP sockets that send what they receive to their owner as messages: once, a
# number of times or always. active-owner.ex covers what happens as they change
# hands and as their connections end.
defmodule NativeActiveTcp do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    server()
    client()
    streams()
    back_and_forth()
    switches()
    reads()
    counts()
    values()
    lists()
    inherits()
    listeners()
    buffers()
    lengths()
    ipv6()
    reads_of_others()
  end

  # Diagnosed for the options.
  def unknown_mode, do: :gen_tcp.listen(0, [:binary, active: :twice])
  def large_count, do: :gen_tcp.connect(@ip, 1, [:binary, active: 32_768])

  # An acceptor hands each connection to a handler while it is passive. The
  # handler asks for one message at a time.
  defp server do
    IO.puts("server")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    main = self()

    acceptor =
      spawn(fn ->
        for _connection <- 1..3 do
          {:ok, socket} = :gen_tcp.accept(listener, @timeout)
          handler = spawn(fn -> handler(main) end)
          :ok = :gen_tcp.controlling_process(socket, handler)
          send(handler, {:ready, socket})
        end
      end)

    down = Process.monitor(acceptor)

    clients =
      for number <- 1..3 do
        {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
        {number, client}
      end

    await(down)

    for {number, client} <- clients, word <- ["hello", "again"] do
      request = "#{word} #{number}"
      :ok = :gen_tcp.send(client, request)
      IO.inspect(:gen_tcp.recv(client, byte_size(request), @timeout))
    end

    for {_number, client} <- clients do
      :ok = :gen_tcp.close(client)

      receive do
        {:handled, count, port} -> IO.inspect({count, port})
      end
    end
  end

  defp handler(main) do
    receive do
      {:ready, socket} -> handle(socket, main, 0)
    end
  end

  defp handle(socket, main, count) do
    :ok = :inet.setopts(socket, active: :once)

    receive do
      {:tcp, ^socket, data} ->
        :ok = :gen_tcp.send(socket, String.upcase(data))
        handle(socket, main, count + 1)

      {:tcp_closed, ^socket} ->
        send(main, {:handled, count, :inet.port(socket)})
        :ok
    end
  end

  # A client that gets each response as a message.
  defp client do
    IO.puts("client")
    {listener, client, accepted} = connection(active: :once)

    for request <- ["one", "two", "three"] do
      :ok = :gen_tcp.send(client, request)
      {:ok, ^request} = :gen_tcp.recv(accepted, byte_size(request), @timeout)
      :ok = :gen_tcp.send(accepted, "re: " <> request)
      IO.inspect(next(client))
      IO.inspect(mode(client))
      IO.inspect(:inet.setopts(client, active: :once))
      IO.inspect(mode(client))
    end

    :ok = :gen_tcp.close(accepted)
    IO.inspect(next(client))
    IO.inspect(mode(client))
    :ok = :gen_tcp.close(listener)
  end

  defp streams do
    IO.puts("streams")
    data = :binary.copy("0123456789abcdef", 65_536)

    for mode <- [true, :once, 1, 7] do
      {_listener, client, accepted} = connection(active: false)
      :ok = :inet.setopts(client, active: mode)

      {sender, down} =
        spawn_monitor(fn ->
          :ok = :gen_tcp.send(accepted, data)
          :ok = :gen_tcp.send(accepted, "end")
          receive(do: (:close -> :gen_tcp.close(accepted)))
        end)

      received = stream(client, mode, byte_size(data) + 3, [])
      IO.inspect({mode, received == data <> "end"})
      # The end has a message too, which counts as none of those.
      :ok = :inet.setopts(client, active: false)
      _passive = received(client)
      :ok = :inet.setopts(client, active: :once)
      send(sender, :close)
      IO.inspect(next(client))
      await(down)
    end
  end

  defp stream(_socket, _mode, 0, received), do: IO.iodata_to_binary(Enum.reverse(received))

  defp stream(socket, mode, left, received) do
    receive do
      {:tcp, ^socket, data} ->
        ask_again(socket, mode)
        stream(socket, mode, left - byte_size(data), [data | received])

      {:tcp_passive, ^socket} ->
        :ok = :inet.setopts(socket, active: mode)
        stream(socket, mode, left, received)
    after
      @timeout -> {:missing, left}
    end
  end

  defp ask_again(socket, :once), do: :ok = :inet.setopts(socket, active: :once)
  defp ask_again(_socket, _mode), do: :ok

  # What arrives while the socket is passive waits for a read.
  defp back_and_forth do
    IO.puts("back and forth")
    {_listener, client, accepted} = connection(active: true)

    for number <- 1..3 do
      :ok = :gen_tcp.send(accepted, "message #{number}")
      IO.inspect(next(client))
      IO.inspect(:inet.setopts(client, active: false))
      :ok = :gen_tcp.send(accepted, "read #{number}")
      IO.inspect(:gen_tcp.recv(client, 4, @timeout))
      IO.inspect(received(client))
      # The rest, which no read has taken.
      IO.inspect(:inet.setopts(client, active: true))
      IO.inspect(next(client))
    end
  end

  # However often the mode changes before the bytes arrive, they do. What the
  # runtime does for one change can overlap the next, so the time between them
  # varies.
  defp switches do
    IO.puts("switches")
    {_listener, client, accepted} = connection(active: true)

    found =
      for number <- 1..4_000 do
        :ok = :inet.setopts(client, active: false)
        :ok = :inet.setopts(client, active: true)
        work(rem(number, 400) * 10)
        :ok = :inet.setopts(client, active: false)
        :ok = :inet.setopts(client, active: true)
        :ok = :gen_tcp.send(accepted, <<number::16>>)
        next(client) == {:tcp, <<number::16>>}
      end

    IO.inspect(Enum.uniq(found))
  end

  # Takes a little longer for each number.
  defp work(0), do: :ok
  defp work(number), do: work(number - 1)

  defp reads do
    IO.puts("reads")
    {listener, client, accepted} = connection(active: true)
    IO.inspect(:gen_tcp.recv(client, 0))
    IO.inspect(:gen_tcp.recv(client, 0, 0))
    IO.inspect(:gen_tcp.recv(client, 100_000_000, @timeout))
    :ok = :inet.setopts(listener, active: true)
    IO.inspect(:gen_tcp.recv(listener, 0, 0))

    for mode <- [:once, 3] do
      :ok = :inet.setopts(client, active: false)
      IO.inspect(:inet.setopts(client, active: mode))
      IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    end

    :ok = :gen_tcp.send(accepted, "x")
    IO.inspect(next(client))
    :ok = :inet.setopts(client, active: false)
    IO.inspect(:gen_tcp.recv(client, 0, 0))
  end

  defp counts do
    IO.puts("counts")
    {_listener, client, accepted} = connection(active: 2)

    for data <- ["a", "b"] do
      :ok = :gen_tcp.send(accepted, data)
      IO.inspect(next(client))
      IO.inspect(mode(client))
    end

    IO.inspect(next(client))
    :ok = :gen_tcp.send(accepted, "c")
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    IO.inspect(received(client))

    # A program that keeps a window open.
    :ok = :inet.setopts(client, active: 3)
    :ok = :gen_tcp.send(accepted, "d")
    IO.inspect(next(client))
    IO.inspect(:inet.setopts(client, active: 2))
    IO.inspect(mode(client))

    for data <- ["e", "f", "g", "h"] do
      :ok = :gen_tcp.send(accepted, data)
      IO.inspect(next(client))
    end

    IO.inspect(next(client))
    IO.inspect(mode(client))
  end

  # OTP adds a count to the messages that are left. It tells the owner whenever
  # that makes zero, even if it was zero before.
  defp values do
    IO.puts("values")
    {_listener, client, _accepted} = connection(active: false)

    for value <- [
          5,
          5,
          -3,
          -7,
          -7,
          0,
          0,
          32_767,
          1,
          -1,
          1,
          -32_768,
          32_768,
          -32_769,
          99_999_999_999_999_999_999,
          :once,
          4,
          true,
          4,
          false,
          4,
          -1,
          :twice,
          nil,
          true,
          true,
          0,
          "a",
          1.0,
          [true]
        ] do
      set = :inet.setopts(client, active: value)
      IO.inspect({value, set, mode(client), received(client)})
    end

    # What a program reads it can set.
    :ok = :inet.setopts(client, active: 6)
    {:ok, [active: count]} = :inet.getopts(client, [:active])
    :ok = :inet.setopts(client, active: false)
    IO.inspect({:inet.setopts(client, active: count), mode(client)})
    {:ok, options} = :inet.getopts(client, [:active, :nodelay])
    IO.inspect(Keyword.get(options, :active))
  end

  # OTP goes from the last option to the first.
  defp lists do
    IO.puts("lists")
    {_listener, client, _accepted} = connection(active: false)
    IO.inspect({:inet.setopts(client, active: 2, active: 3), mode(client)})
    IO.inspect({:inet.setopts(client, active: 2, active: false), mode(client)})
    IO.inspect({:inet.setopts(client, active: false, active: 2), mode(client)})
    IO.inspect({:inet.setopts(client, active: 0, active: 0), mode(client), received(client)})
    IO.inspect({:inet.setopts(client, active: 5, nodelay: :yes), mode(client)})
    # One that is too large leaves those before it unset.
    :ok = :inet.setopts(client, active: 32_767)
    IO.inspect(:inet.setopts(client, exit_on_close: false, active: 5, buffer: 77))
    IO.inspect(:inet.getopts(client, [:active, :exit_on_close, :buffer]))
  end

  # An accepted socket starts with the mode that its listener has by then.
  defp inherits do
    IO.puts("inherits")

    {:ok, unsaid} = :gen_tcp.listen(0, [:binary, ip: @ip])
    inherited(unsaid, 1)
    {:ok, always} = :gen_tcp.listen(0, [:binary, ip: @ip, active: true])
    inherited(always, 1)
    {:ok, once} = :gen_tcp.listen(0, [:binary, ip: @ip, active: :once])
    inherited(once, 1)
    {:ok, count} = :gen_tcp.listen(0, [:binary, ip: @ip, active: 2])
    inherited(count, 1)
    {:ok, last} = :gen_tcp.listen(0, [:binary, ip: @ip, active: 5, active: true, active: 1])
    inherited(last, 2)
    {:ok, passive} = :gen_tcp.listen(0, [:binary, ip: @ip, active: false])
    :ok = :inet.setopts(passive, active: 1)
    inherited(passive, 2)
  end

  defp inherited(listener, messages) do
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary])
    IO.inspect(mode(client))
    # It arrives before the socket has an owner.
    :ok = :gen_tcp.send(client, "early")
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    for _message <- 1..messages, do: IO.inspect(next(accepted))
    left = mode(accepted)
    IO.inspect({mode(listener), left})
    :ok = :gen_tcp.send(accepted, "reply")
    IO.inspect(next(client))
    :ok = :gen_tcp.close(client)
    IO.inspect(last(accepted, left))
  end

  defp last(socket, {:ok, false}), do: {:inet.setopts(socket, active: :once), next(socket)}
  defp last(socket, _mode), do: next(socket)

  # A listener has nothing to send but the end of its count.
  defp listeners do
    IO.puts("listeners")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, ip: @ip, active: 0])
    IO.inspect({mode(listener), received(listener)})
    {:ok, listener} = :gen_tcp.listen(0, [:binary, ip: @ip, active: -4])
    IO.inspect({mode(listener), received(listener)})
    {:ok, listener} = :gen_tcp.listen(0, [:binary, ip: @ip, active: 7])
    IO.inspect({:inet.setopts(listener, active: -7), mode(listener), received(listener)})
    {_listener, client, _accepted} = connection(active: 0)
    IO.inspect({mode(client), received(client)})
    :ok = :inet.setopts(listener, active: true)
    :ok = :gen_tcp.close(listener)
    IO.inspect({:inet.setopts(listener, active: :once), mode(listener), received(listener)})
  end

  # A message holds no more than the buffer does.
  defp buffers do
    IO.puts("buffers")
    {_listener, client, accepted} = connection(active: false)
    :ok = :inet.setopts(client, buffer: 4)
    :ok = :gen_tcp.send(accepted, "abcdefghijk")
    :ok = :inet.setopts(client, active: 2)
    for _message <- 1..3, do: IO.inspect(next(client))
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))

    # Bytes that a read took from the system but did not return.
    :ok = :inet.setopts(client, buffer: 100)

    for mode <- [true, :once, 1] do
      :ok = :gen_tcp.send(accepted, "abcd")
      IO.inspect(:gen_tcp.recv(client, 10, 30))
      :ok = :inet.setopts(client, active: mode)
      IO.inspect(next(client))
      :ok = :inet.setopts(client, active: false)
      IO.inspect(received(client))
      :ok = :gen_tcp.send(accepted, "abcd")
      IO.inspect(:gen_tcp.recv(client, 3, @timeout))
      :ok = :inet.setopts(client, active: mode)
      IO.inspect(next(client))
      :ok = :inet.setopts(client, active: false)
      IO.inspect(received(client))
    end
  end

  # A read that has no time to wait leaves its length to the next one, or to the
  # next message.
  defp lengths do
    IO.puts("lengths")

    for {first, second, timeout} <- [
          {10, 0, 0},
          {10, 0, 20},
          {10, 6, 0},
          {10, 3, @timeout}
        ] do
      {_listener, client, accepted} = connection(active: false)
      :ok = :gen_tcp.send(accepted, "abcd")
      one = :gen_tcp.recv(client, first, 0)
      two = :gen_tcp.recv(client, second, timeout)
      :ok = :gen_tcp.send(accepted, "ABCDEFGHIJ")
      :ok = :gen_tcp.close(accepted)
      IO.inspect({one, two, for(_read <- 1..3, do: :gen_tcp.recv(client, 0, @timeout))})
    end

    {_listener, client, accepted} = connection(active: false)
    :ok = :gen_tcp.send(accepted, "abcd")
    IO.inspect(:gen_tcp.recv(client, 10, 0))
    :ok = :inet.setopts(client, active: :once)
    :ok = :gen_tcp.send(accepted, "efghijkl")
    IO.inspect(next(client))
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
  end

  defp ipv6 do
    IO.puts("IPv6")
    {:ok, listener} = :gen_tcp.listen(0, [:inet6, :binary, active: 1])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect({0, 0, 0, 0, 0, 0, 0, 1}, port, [:inet6, :binary])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    :ok = :gen_tcp.send(client, "request")
    IO.inspect(next(accepted))
    IO.inspect(next(accepted))
    :ok = :gen_tcp.send(accepted, "response")
    IO.inspect(next(client))
    :ok = :gen_tcp.close(accepted)
    IO.inspect(next(client))
  end

  # The owner gets what a read of another process was waiting for.
  defp reads_of_others do
    IO.puts("reads of others")
    {_listener, client, accepted} = connection(active: false)
    main = self()

    reader =
      spawn(fn ->
        send(main, :reads)
        send(main, {:read, read_when_free(client, {:error, :ealready})})
      end)

    down = Process.monitor(reader)
    receive(do: (:reads -> :ok))
    until_busy(client, {:error, :timeout})
    :ok = :inet.setopts(client, active: true)
    :ok = :gen_tcp.send(accepted, "for the owner")
    IO.inspect(next(client))
    :ok = :gen_tcp.close(accepted)
    IO.inspect(next(client))

    receive do
      {:read, found} -> IO.inspect(found)
    end

    await(down)
  end

  defp read_when_free(socket, {:error, :ealready}) do
    read_when_free(socket, :gen_tcp.recv(socket, 0, @timeout))
  end

  defp read_when_free(_socket, found), do: found

  # Returns once another process waits in a read.
  defp until_busy(_socket, {:error, :ealready}), do: :ok

  defp until_busy(socket, {:error, :timeout}) do
    until_busy(socket, :gen_tcp.recv(socket, 0, 0))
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

  # The tags of the messages that a socket has sent already.
  defp received(socket) do
    receive do
      {:tcp, ^socket, _data} -> [:tcp | received(socket)]
      {tag, ^socket} -> [tag | received(socket)]
      {tag, ^socket, _reason} -> [tag | received(socket)]
    after
      0 -> []
    end
  end

  defp mode(socket), do: mode_of(:inet.getopts(socket, [:active]))
  defp mode_of({:ok, [active: mode]}), do: {:ok, mode}
  defp mode_of({:error, reason}), do: {:error, reason}

  defp await(monitor) do
    receive do
      {:DOWN, ^monitor, :process, _process, _reason} -> :ok
    end
  end

  # The options are those of the client.
  defp connection(active: mode) do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = connect(port, mode)
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {listener, client, accepted}
  end

  defp connect(port, true), do: :gen_tcp.connect(@ip, port, [:binary, active: true])
  defp connect(port, false), do: :gen_tcp.connect(@ip, port, [:binary, active: false])
  defp connect(port, :once), do: :gen_tcp.connect(@ip, port, [:binary, active: :once])
  defp connect(port, 0), do: :gen_tcp.connect(@ip, port, [:binary, active: 0])
  defp connect(port, 2), do: :gen_tcp.connect(@ip, port, [:binary, active: 2])
end
