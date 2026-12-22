# The values that the options for the buffers of a socket and for the end of its
# connection take: :sndbuf, :recbuf, :buffer, :linger and :exit_on_close. What
# they do is in socket-endings.ex.
defmodule NativeSocketBuffers do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    defaults()
    given()
    sizes()
    buffer_follows_recbuf()
    linger()
    refused()
    inheritance()
    postgrex()
  end

  # Diagnosed for the options.
  def backlog_name, do: :gen_tcp.listen(0, [:binary, active: false, backlog: :many])
  def backlog_client, do: :gen_tcp.connect(@ip, 1, [:binary, active: false, backlog: 5])
  def linger_number, do: :gen_tcp.listen(0, [:binary, active: false, linger: 5])
  def size_name, do: :gen_tcp.connect(@ip, 1, [:binary, active: false, recbuf: :large])
  # OTP exits for these too.
  def linger_packets, do: :gen_udp.open(0, [:binary, active: false, linger: {true, 5}])
  def exit_packets, do: :gen_udp.open(0, [:binary, active: false, exit_on_close: false])

  defp defaults do
    IO.puts("defaults")
    {listener, client, accepted} = connection()
    show(listener)
    show(client)
    show(accepted)
    show(datagram_socket())
  end

  defp given do
    IO.puts("listen, connect and open")

    {:ok, listener} =
      :gen_tcp.listen(0, [
        :binary,
        active: false,
        ip: @ip,
        sndbuf: 20_000,
        recbuf: 30_000,
        linger: {true, 5},
        exit_on_close: false
      ])

    {:ok, port} = :inet.port(listener)

    {:ok, client} =
      :gen_tcp.connect(@ip, port, [
        :binary,
        active: false,
        buffer: 100,
        recbuf: 40_000,
        sndbuf: 50_000,
        linger: {true, 6}
      ])

    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    show(listener)
    show(client)
    show(accepted)

    # The last of several stays, and only that one counts.
    {:ok, listener} =
      :gen_tcp.listen(0, [
        :binary,
        active: false,
        recbuf: 100_000,
        recbuf: 20_000,
        sndbuf: 9_000,
        sndbuf: 12_000,
        linger: {true, 5},
        linger: {false, 1},
        exit_on_close: false,
        exit_on_close: true
      ])

    show(listener)

    {:ok, first} =
      :gen_udp.open(0, [:binary, active: false, buffer: 10, recbuf: 50_000, sndbuf: 60_000])

    show(first)
    {:ok, second} = :gen_udp.open(0, [:binary, active: false, recbuf: 100_000])
    show(second)
    {:ok, third} = :gen_udp.open(0, [:binary, active: false, recbuf: 30_000, buffer: -5])
    show(third)
  end

  # The system doubles a size and has a least and a largest one, which a negative
  # size stands for. OTP keeps 32 bits.
  defp sizes do
    IO.puts("sizes")

    for size <- [
          0,
          1,
          -1,
          5_000,
          9_216,
          9_217,
          65_537,
          2_147_483_647,
          2_147_483_648,
          4_294_967_295,
          4_294_967_296,
          4_294_987_296,
          -4_294_947_296,
          -9_223_372_036_854_775_808,
          99_999_999_999_999_999_999_999,
          -99_999_999_999_999_999_999_999
        ] do
      {listener, client, _accepted} = connection()

      for socket <- [listener, client] do
        IO.inspect({size, :inet.setopts(socket, sndbuf: size), sizes(socket)})
        IO.inspect({size, :inet.setopts(socket, recbuf: size), sizes(socket)})
        IO.inspect({size, :inet.setopts(socket, buffer: size), sizes(socket)})
      end

      datagrams = datagram_socket()
      IO.inspect({size, :inet.setopts(datagrams, sndbuf: size), sizes(datagrams)})
      IO.inspect({size, :inet.setopts(datagrams, recbuf: size), sizes(datagrams)})
      IO.inspect({size, :inet.setopts(datagrams, buffer: size), sizes(datagrams)})
    end
  end

  # OTP makes its own buffer as large as :recbuf, unless the program chose one.
  defp buffer_follows_recbuf do
    IO.puts("buffer follows recbuf")
    {listener, _client, _accepted} = connection()
    follows(listener)
    follows(datagram_socket())
    {listener, client, _accepted} = connection()

    for socket <- [listener, client, datagram_socket()] do
      # The last of these is set first.
      IO.inspect({:inet.setopts(socket, recbuf: 20_000, recbuf: 50_000), sizes(socket)})
      IO.inspect({:inet.setopts(socket, buffer: 30, recbuf: 60_000), sizes(socket)})
      IO.inspect({:inet.setopts(socket, recbuf: 70_000), sizes(socket)})
      IO.inspect({:inet.setopts(socket, buffer: 1, buffer: 2), sizes(socket)})
      IO.inspect({:inet.setopts(socket, recbuf: 80_000, buffer: 40), sizes(socket)})
    end
  end

  defp follows(socket) do
    for size <- [5_000, 10_000, 8_000, 65_536, 65_537, 300_000, 10_000] do
      IO.inspect({size, :inet.setopts(socket, recbuf: size), sizes(socket)})
    end
  end

  defp linger do
    IO.puts("linger")
    {listener, client, accepted} = connection()

    # The system ignores the time without lingering, and still reports the last.
    for socket <- [listener, client, accepted, datagram_socket()],
        value <- [
          {false, 7},
          {true, 5},
          {false, 0},
          {false, 9},
          {true, 0},
          {false, 3},
          {true, 30_000},
          {true, 4_294_967_301},
          {true, 2_147_483_647},
          {true, -1},
          {false, -2},
          {true, 99_999_999_999_999_999_999_999}
        ] do
      IO.inspect({value, :inet.setopts(socket, linger: value), :inet.getopts(socket, [:linger])})
    end

    socket = datagram_socket()
    IO.inspect(:inet.setopts(socket, linger: {true, 1}, linger: {true, 2}))
    {:ok, [linger: {lingers, seconds}]} = :inet.getopts(socket, [:linger])
    IO.inspect({lingers, seconds + 1})
    IO.inspect(:inet.getopts(socket, [:linger, :mode, :buffer]))
    IO.inspect(:inet.getopts(socket, [:linger, :buffer]))
  end

  # One bad value changes nothing.
  defp refused do
    IO.puts("refused")
    {listener, client, _accepted} = connection()

    for socket <- [listener, client, datagram_socket()] do
      for value <- [:large, nil, true, 1.0, "5", {5}, [5]] do
        IO.inspect({
          value,
          :inet.setopts(socket, exit_on_close: false, sndbuf: value),
          :inet.setopts(socket, exit_on_close: false, recbuf: value),
          :inet.setopts(socket, buffer: value, exit_on_close: false)
        })
      end

      for value <- [
            true,
            5,
            nil,
            {true},
            {true, 1, 2},
            {1, 5},
            {true, :soon},
            {nil, 5},
            {true, 1.0},
            [true, 5],
            "5"
          ] do
        IO.inspect({value, :inet.setopts(socket, buffer: 7, linger: value)})
      end

      for value <- [1, nil, :no, "false", {false}] do
        IO.inspect({value, :inet.setopts(socket, buffer: 7, exit_on_close: value)})
      end

      show(socket)
    end
  end

  # An accepted socket starts with what its listener has by then. OTP forgets
  # that the program chose the buffer.
  defp inheritance do
    IO.puts("inheritance")

    {:ok, listener} =
      :gen_tcp.listen(0, [:binary, active: false, ip: @ip, buffer: 100, linger: {true, 3}])

    {:ok, port} = :inet.port(listener)
    {:ok, _client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, first} = :gen_tcp.accept(listener, @timeout)
    show(first)
    IO.inspect({:inet.setopts(listener, recbuf: 50_000), sizes(listener)})
    IO.inspect({:inet.setopts(first, recbuf: 50_000), sizes(first)})
    :ok = :inet.setopts(listener, linger: {false, 1}, exit_on_close: false, buffer: 200)
    {:ok, _client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, second} = :gen_tcp.accept(listener, @timeout)
    show(second)
    show(first)
  end

  # What Postgrex does with a new connection.
  defp postgrex do
    IO.puts("postgrex")
    {_listener, client, _accepted} = connection()
    :ok = :inet.setopts(client, sndbuf: 40_000, recbuf: 30_000)

    {:ok, [sndbuf: sndbuf, recbuf: recbuf, buffer: buffer]} =
      :inet.getopts(client, [:sndbuf, :recbuf, :buffer])

    :ok = :inet.setopts(client, buffer: buffer |> max(sndbuf) |> max(recbuf))
    IO.inspect(sizes(client))
  end

  defp sizes(socket), do: :inet.getopts(socket, [:sndbuf, :recbuf, :buffer])

  defp show(socket) do
    IO.inspect(:inet.getopts(socket, [:sndbuf, :recbuf, :buffer, :linger, :exit_on_close]))
  end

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
