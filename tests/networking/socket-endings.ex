# What the options in socket-buffers.ex do, and :backlog: how many connections
# wait for a listener, how much a read takes, and how a connection ends.
defmodule NativeSocketEndings do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    backlog()
    reads()
    reads_after_timeout()
    size_while_waiting()
    polls()
    packets()
    half_closed()
    exit_on_close_later()
    after_peer_closed()
    closes()
    lingers()
  end

  # A connection waits until the program accepts it. The system takes one more
  # than the backlog, and lets others try again.
  defp backlog do
    IO.puts("backlog")
    {:ok, none} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, backlog: 0])
    waiting("0", none)
    {:ok, last} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, backlog: 9, backlog: 2])
    waiting("9 and then 2", last)
    {:ok, default} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    waiting("default", default)
    {:ok, yes} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, backlog: true])
    waiting("true", yes)
    {:ok, no} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, backlog: false])
    waiting("false", no)
    # OTP keeps 16 bits.
    {:ok, wrapped} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, backlog: 65_537])
    waiting("65537", wrapped)
    {:ok, large} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, backlog: 1024])
    waiting("1024", large)
    {:ok, negative} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, backlog: -1])
    waiting("-1", negative)
    {:ok, ipv6} = :gen_tcp.listen(0, [:inet6, :binary, active: false, backlog: 3])
    waiting("3 with IPv6", ipv6)

    # It is not an option of an open socket.
    IO.inspect(:inet.setopts(large, backlog: 5))
    IO.inspect(:inet.getopts(large, [:backlog]))
    IO.inspect(:inet.setopts(datagram_socket(), backlog: 5))
  end

  defp waiting(name, listener) do
    {:ok, port} = :inet.port(listener)

    first_to_wait =
      Enum.find(1..12, fn _number ->
        :gen_tcp.connect(@ip, port, [:binary, active: false], 250) == {:error, :timeout}
      end)

    IO.inspect({name, first_to_wait})
  end

  # A read of any length takes no more than the buffer holds.
  defp reads do
    IO.puts("reads")
    # The system passes this many bytes on at once.
    data = :binary.copy("0123456789abcdef", 1_875)

    for buffer <- [1, 10, 9_216, 9_217, 20_000, 29_999, 30_000, 2_000_000_000] do
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, buffer: buffer)
      :ok = :gen_tcp.send(accepted, data)
      {:ok, first} = :gen_tcp.recv(client, 0, @timeout)
      IO.inspect({buffer, byte_size(first), first == binary_part(data, 0, byte_size(first))})
      :ok = :gen_tcp.close(accepted)
      IO.inspect(byte_size(first) + received(client))
    end

    {_listener, client, accepted} = connection()
    :ok = :inet.setopts(client, recbuf: 20_000)
    :ok = :gen_tcp.send(accepted, data)
    {:ok, first} = :gen_tcp.recv(client, 0, @timeout)
    IO.inspect(byte_size(first))
    # A length counts, not the buffer.
    :ok = :inet.setopts(client, buffer: 1)
    IO.inspect(:gen_tcp.recv(client, 15, @timeout))

    # A listener's buffer is that of its connections.
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, buffer: 4])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    :ok = :gen_tcp.send(client, "abcdef")
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
  end

  # The buffer that OTP makes for a read stays until the program has all of its
  # bytes, even if that read finds none.
  defp reads_after_timeout do
    IO.puts("reads after a timeout")
    after_timeout([0], 3, [0, 0])
    after_timeout([0], 3, [2, 0, 0, 0, 0])
    after_timeout([4], 9_216, [0, 0])
    after_timeout([4], 2, [0, 0, 0, 0])
    after_timeout([4], 9_216, [5, 0])
    after_timeout([4], 9_216, [1, 0])
    after_timeout([4, 8], 9_216, [0, 0])
    after_timeout([8, 4], 9_216, [0, 0])
    after_timeout([4, 0], 9_216, [0, 0])

    # Bytes that a read found but could not return.
    {_listener, client, accepted} = connection()
    :ok = :gen_tcp.send(accepted, "x")
    IO.inspect(:gen_tcp.recv(client, 4, 50))
    :ok = :inet.setopts(client, buffer: 2)
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    :ok = :gen_tcp.send(accepted, "abcdef")
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
  end

  defp after_timeout(lengths, buffer, reads) do
    {_listener, client, accepted} = connection()
    for length <- lengths, do: {:error, :timeout} = :gen_tcp.recv(client, length, 20)
    :ok = :inet.setopts(client, buffer: buffer)
    :ok = :gen_tcp.send(accepted, "abcdefghijkl")
    :ok = :gen_tcp.close(accepted)
    found = for length <- reads, do: :gen_tcp.recv(client, length, @timeout)
    IO.inspect({lengths, buffer, reads, found})
  end

  # A TCP read keeps the size that the buffer had when it began. A packet gets
  # the size that it has by then.
  defp size_while_waiting do
    IO.puts("size while waiting")
    {_listener, client, accepted} = connection()
    reader = reader(fn -> :gen_tcp.recv(client, 0, @timeout) end)
    until_busy(fn -> :gen_tcp.recv(client, 0, 0) end)
    :ok = :inet.setopts(client, buffer: 3)
    :ok = :gen_tcp.send(accepted, "abcdef")
    finish(reader)

    datagrams = datagram_socket()
    {:ok, port} = :inet.port(datagrams)
    reader = reader(fn -> data(:gen_udp.recv(datagrams, 0, @timeout)) end)
    until_busy(fn -> :gen_udp.recv(datagrams, 0, 0) end)
    :ok = :inet.setopts(datagrams, buffer: 3)
    :ok = :gen_udp.send(datagram_socket(), @ip, port, "abcdef")
    finish(reader)
  end

  defp reader(read) do
    main = self()

    reader =
      spawn_monitor(fn ->
        send(main, :reads)
        IO.inspect(read_when_free(read))
      end)

    receive(do: (:reads -> reader))
  end

  defp read_when_free(read), do: read_when_free(read, {:error, :ealready})
  defp read_when_free(read, {:error, :ealready}), do: read_when_free(read, read.())
  defp read_when_free(_read, found), do: found

  # Returns once another process waits in a read.
  defp until_busy(read), do: until_busy(read, {:error, :timeout})
  defp until_busy(_read, {:error, :ealready}), do: :ok
  defp until_busy(read, {:error, :timeout}), do: until_busy(read, read.())

  defp finish({process, down}) do
    receive do
      {:DOWN, ^down, :process, ^process, :normal} -> :ok
    end
  end

  # A process that reads again and again without waiting lets others run.
  defp polls do
    IO.puts("polls")
    {_listener, client, accepted} = connection()
    spawn(fn -> :gen_tcp.send(accepted, "a") end)
    IO.inspect(poll(fn -> :gen_tcp.recv(client, 0, 0) end))
    datagrams = datagram_socket()
    {:ok, port} = :inet.port(datagrams)
    spawn(fn -> :gen_udp.send(datagram_socket(), @ip, port, "b") end)
    IO.inspect(poll(fn -> data(:gen_udp.recv(datagrams, 0, 0)) end))
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    spawn(fn -> connect_and_send(port) end)
    IO.inspect(poll(fn -> accept_and_read(:gen_tcp.accept(listener, 0)) end))
  end

  defp poll(read), do: poll(read, {:error, :timeout})
  defp poll(_read, {:ok, data}), do: data
  defp poll(read, {:error, :timeout}), do: poll(read, read.())

  defp connect_and_send(port) do
    {:ok, socket} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    :gen_tcp.send(socket, "c")
  end

  defp accept_and_read({:ok, socket}), do: :gen_tcp.recv(socket, 1, @timeout)
  defp accept_and_read({:error, reason}), do: {:error, reason}

  # The buffer cuts a longer packet off.
  defp packets do
    IO.puts("packets")
    sender = datagram_socket()

    for buffer <- [1, 10, 9_216, 9_217, 20_000, 65_536, 2_000_000_000] do
      {:ok, receiver} = :gen_udp.open(0, [:binary, active: false, recbuf: 200_000])
      :ok = :inet.setopts(receiver, buffer: buffer)

      IO.inspect(
        {buffer, Enum.map([5, 9_216, 9_217, 30_000, 65_507, 0], &packet(sender, receiver, &1))}
      )
    end

    {:ok, receiver} = :gen_udp.open(0, [:binary, active: false])
    IO.inspect(packet(sender, receiver, 9_217))
    :ok = :inet.setopts(receiver, recbuf: 30_000)
    IO.inspect(packet(sender, receiver, 9_217))
    {:ok, receiver} = :gen_udp.open(0, [:binary, active: false, buffer: 6, recbuf: 30_000])
    IO.inspect(packet(sender, receiver, 9_217))
  end

  defp packet(sender, receiver, size) do
    {:ok, port} = :inet.port(receiver)
    :ok = :gen_udp.send(sender, @ip, port, :binary.copy("x", size))
    {:ok, data} = data(:gen_udp.recv(receiver, 0, @timeout))
    byte_size(data)
  end

  # Leaves out the sender, whose port differs each time.
  defp data({:ok, {_ip, _port, data}}), do: {:ok, data}
  defp data({:error, reason}), do: {:error, reason}

  # Without :exit_on_close, the end of what the peer sends leaves the other half
  # of the connection open until the program closes it.
  defp half_closed do
    IO.puts("half closed")

    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, exit_on_close: false])

    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    answers(client, accepted)
    IO.inspect(:gen_tcp.shutdown(accepted, :write))
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    IO.inspect(:gen_tcp.close(accepted))
    IO.inspect(:inet.port(accepted))
    IO.inspect(:inet.getopts(accepted, [:exit_on_close]))

    # As set later, on either end.
    {_listener, client, accepted} = connection()
    :ok = :inet.setopts(accepted, exit_on_close: false)
    answers(client, accepted)
    {_listener, client, accepted} = connection()
    :ok = :inet.setopts(client, exit_on_close: false)
    answers(accepted, client)

    # The default ends all of it.
    {_listener, client, accepted} = connection()
    :ok = :inet.setopts(accepted, exit_on_close: false)
    :ok = :inet.setopts(accepted, exit_on_close: true)
    :ok = :gen_tcp.shutdown(client, :write)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    addresses(accepted)
    IO.inspect(:gen_tcp.send(accepted, "x"))
    IO.inspect(:gen_tcp.send(accepted, "x"))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
  end

  defp answers(asks, answers) do
    :ok = :gen_tcp.send(asks, "question")
    :ok = :gen_tcp.shutdown(asks, :write)
    IO.inspect(:gen_tcp.recv(answers, 8, @timeout))
    IO.inspect(:gen_tcp.recv(answers, 0, @timeout))
    addresses(answers)
    IO.inspect(:gen_tcp.recv(answers, 0, @timeout))
    IO.inspect(:inet.getopts(answers, [:exit_on_close, :nodelay, :linger]))
    IO.inspect(:gen_tcp.send(answers, "ans"))
    IO.inspect(:gen_tcp.send(answers, "wer"))
    IO.inspect(:gen_tcp.recv(asks, 6, @timeout))
  end

  defp addresses(socket) do
    IO.inspect({
      match?({:ok, _port}, :inet.port(socket)),
      match?({:ok, _address}, :inet.sockname(socket)),
      match?({:ok, _address}, :inet.peername(socket))
    })
  end

  # The option counts when a read finds the end, which each read after it does.
  defp exit_on_close_later do
    IO.puts("exit_on_close after the end")
    {_listener, client, accepted} = connection()
    :ok = :inet.setopts(accepted, exit_on_close: false)
    :ok = :gen_tcp.shutdown(client, :write)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :inet.setopts(accepted, exit_on_close: true)
    addresses(accepted)
    IO.inspect(:gen_tcp.send(accepted, "still open"))
    IO.inspect(:gen_tcp.recv(client, 10, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    addresses(accepted)
    IO.inspect(:gen_tcp.send(accepted, "x"))
    IO.inspect(:gen_tcp.send(accepted, "x"))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
  end

  # Only OTP's own options are left then, and still take values.
  defp after_peer_closed do
    IO.puts("after the peer closed")
    {_listener, client, accepted} = connection()
    :ok = :gen_tcp.close(client)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))

    names = fn ->
      :inet.getopts(accepted, [:sndbuf, :recbuf, :buffer, :linger, :exit_on_close])
    end

    IO.inspect(names.())
    IO.inspect(:inet.setopts(accepted, recbuf: 50_000, sndbuf: 5, linger: {true, 3}))
    IO.inspect(names.())
    IO.inspect(:inet.setopts(accepted, buffer: 5, exit_on_close: false))
    IO.inspect(names.())
    IO.inspect(:inet.setopts(accepted, linger: 3))
    IO.inspect(:gen_tcp.send(accepted, "x"))
    IO.inspect(:gen_tcp.send(accepted, "x"))
    :ok = :gen_tcp.close(accepted)
    IO.inspect(names.())
    IO.inspect(:inet.setopts(accepted, buffer: 5))
  end

  # To linger for no time resets the connection, so the peer cannot send either.
  defp closes do
    IO.puts("closes")

    for linger <- [{false, 0}, {true, 5}, {true, 0}] do
      IO.inspect(linger)
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, exit_on_close: false)
      :ok = :inet.setopts(accepted, linger: linger)
      :ok = :gen_tcp.send(accepted, "last")
      IO.inspect(:gen_tcp.close(accepted))
      IO.inspect(:gen_tcp.recv(client, 4, @timeout))
      ended(client)

      # The end of the owner closes the socket in the same way.
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, exit_on_close: false)
      :ok = :inet.setopts(accepted, linger: linger)
      {owner, down} = spawn_monitor(fn -> receive(do: (:done -> :ok)) end)
      :ok = :gen_tcp.controlling_process(accepted, owner)
      send(owner, :done)
      finish({owner, down})
      ended(client)

      # So does a close while another process reads.
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, exit_on_close: false)
      :ok = :inet.setopts(accepted, linger: linger)
      reader = reader(fn -> :gen_tcp.recv(accepted, 0, @timeout) end)
      until_busy(fn -> :gen_tcp.recv(accepted, 0, 0) end)
      closed = :gen_tcp.close(accepted)
      finish(reader)
      IO.inspect(closed)
      ended(client)
    end

    # The option of a listener is that of its connections, not of itself.
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, linger: {true, 0}])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false, exit_on_close: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    :ok = :gen_tcp.close(listener)
    IO.inspect(:gen_tcp.send(accepted, "open"))
    IO.inspect(:gen_tcp.recv(client, 4, @timeout))
    :ok = :gen_tcp.close(accepted)
    ended(client)
  end

  defp ended(socket) do
    IO.inspect(:gen_tcp.recv(socket, 0, @timeout))
    # The first send after a close arrives, and the reply to it is a reset.
    IO.inspect(:gen_tcp.send(socket, "x"))
    IO.inspect(Enum.any?(1..1_000_000, fn _number -> :gen_tcp.send(socket, "x") != :ok end))
    IO.inspect(:gen_tcp.send(socket, "x"))
    addresses(socket)
  end

  # Whether the peer gets what the system still had to send.
  defp lingers do
    IO.puts("lingers")
    data = :binary.copy("0123456789abcdef", 12_500)

    for linger <- [{false, 0}, {true, 1}, {true, 0}] do
      {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, recbuf: 5_000])
      {:ok, port} = :inet.port(listener)
      {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false, sndbuf: 400_000])

      {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
      :ok = :inet.setopts(client, linger: linger)
      :ok = :gen_tcp.send(client, data)

      if linger == {true, 0} do
        :ok = :gen_tcp.close(client)
        IO.inspect({linger, received(accepted) < byte_size(data)})
      else
        # OTP may wait in the call for as long as the socket lingers.
        reader = reader(fn -> received(accepted) end)
        :ok = :gen_tcp.close(client)
        finish(reader)
      end
    end
  end

  # The bytes that come before the end.
  defp received(socket), do: received(socket, {:ok, ""}, 0)

  defp received(socket, {:ok, data}, count) do
    received(socket, :gen_tcp.recv(socket, 0, @timeout), count + byte_size(data))
  end

  defp received(_socket, {:error, :closed}, count), do: count

  defp connection do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {listener, client, accepted}
  end

  defp datagram_socket do
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false])
    socket
  end
end
