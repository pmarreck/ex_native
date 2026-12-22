# TCP sockets that receive lines, how :packet, :packet_size and :line_delimiter
# are set and read, and what a change of them does with bytes that have arrived
# already. tcp-packet.ex covers packets that start with their length.
defmodule NativeTcpLines do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    lines()
    fragments()
    delimiters()
    buffers()
    limits()
    ends()
    active()
    protocol()
    active_protocol()
    lengths_left()
    changes_while_active()
    changes_as_it_starts()
    another_process()
    values()
    refused()
    inheritance()
    datagrams()
    named(System.get_env("PACKET_TYPE"))
  end

  # Diagnosed for the options.
  def delimited_listener, do: :gen_tcp.listen(0, [:binary, active: false, line_delimiter: ?;])
  def named_delimiter, do: :gen_tcp.connect(@ip, 1, [:binary, active: false, line_delimiter: :lf])
  def packet_datagrams, do: :gen_udp.open(0, [:binary, active: false, packet: 2])

  def set_http do
    {client, _accepted} = pair()
    :inet.setopts(client, packet: :http)
  end

  defp lines do
    IO.puts("lines")

    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, packet: :line])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false, packet: :line])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    :ok = :gen_tcp.send(client, ["one\ntwo\r\n\n", 0, "\nthree", ?\n, "part"])
    for _line <- 1..5, do: IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 3, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 0, 0))
    IO.inspect(:gen_tcp.recv(accepted, 0, 1))
    :ok = :gen_tcp.send(client, " and rest\nmore")
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    # A line that is sent goes out as it is.
    IO.inspect(:gen_tcp.send(accepted, "no end"))
    IO.inspect(:gen_tcp.send(accepted, []))
    IO.inspect(:gen_tcp.recv(client, 0, 0))
    IO.inspect(:gen_tcp.send(accepted, "\n"))
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
  end

  defp fragments do
    IO.puts("fragments")

    for active <- [false, true] do
      {client, accepted} = pair()
      :ok = :inet.setopts(client, nodelay: true)
      :ok = :inet.setopts(accepted, packet: :line, active: active)

      {_sender, down} =
        spawn_monitor(fn ->
          for <<byte <- "in parts\n\nend\n">>, do: :ok = :gen_tcp.send(client, <<byte>>)
        end)

      for _line <- 1..3 do
        IO.inspect(if active, do: next(accepted), else: :gen_tcp.recv(accepted, 0, @timeout))
      end

      await(down)
    end
  end

  defp delimiters do
    IO.puts("delimiters")

    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)

    {:ok, client} =
      :gen_tcp.connect(@ip, port, [:binary, active: false, packet: :line, line_delimiter: ?;])

    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    :ok = :gen_tcp.send(accepted, "one;two\n;;three\nfour;")
    for _line <- 1..4, do: IO.inspect(:gen_tcp.recv(client, 0, @timeout))

    # OTP keeps eight bits.
    for delimiter <- [0, 255, 256 + ?z, -1, 4_294_967_296 + ?q, 99_999_999_999_999_999_999_999] do
      set = :inet.setopts(client, line_delimiter: delimiter)
      :ok = :gen_tcp.send(accepted, <<"a", 0, "b", 255, "czdqe", delimiter::8>>)
      IO.inspect({delimiter, set, :gen_tcp.recv(client, 0, @timeout)})
      :ok = :inet.setopts(client, packet: :raw)
      _rest = :gen_tcp.recv(client, 0, 0)
      :ok = :inet.setopts(client, packet: :line)
    end

    # It takes effect for bytes that have arrived.
    :ok = :inet.setopts(client, line_delimiter: ?\n)
    :ok = :gen_tcp.send(accepted, "a\nb;c\nd;e\n")
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    :ok = :inet.setopts(client, line_delimiter: ?;)
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    :ok = :inet.setopts(client, line_delimiter: ?\n)
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))

    # Also for some in which a read has found no other one.
    :ok = :gen_tcp.send(accepted, "f;g")
    IO.inspect(:gen_tcp.recv(client, 0, 1))
    :ok = :inet.setopts(client, line_delimiter: ?;)
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
  end

  # OTP cuts a line that does not fit into its buffer.
  defp buffers do
    IO.puts("buffers")

    for buffer <- [1, 2, 3, 4, 5, 100], active <- [false, true] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: :line, buffer: buffer)
      :ok = :inet.setopts(accepted, active: active)
      :ok = :gen_tcp.send(client, "ab\nabcd\n\nabcde\n!\n")
      IO.inspect({buffer, read_lines(accepted, active, "")})
    end

    # Without a :buffer option it has 9216 bytes, or as many as :recbuf.
    for size <- [9_215, 9_216, 9_217, 30_000] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: :line)
      if size == 30_000, do: :ok = :inet.setopts(accepted, recbuf: 20_000), else: nil
      :ok = :gen_tcp.send(client, [:binary.copy("x", size - 1), "\n!\n"])
      IO.inspect({size, sizes(accepted)})
    end

    # A socket that is active makes its buffer when something arrives. One that
    # gets a count or :once has it from then on.
    for active <- [true, 9] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: :line)
      :ok = :inet.setopts(accepted, active: active)
      :ok = :inet.setopts(accepted, buffer: 3)
      :ok = :gen_tcp.send(client, "abcde\nabcde\n!\n")
      IO.inspect({active, read_lines(accepted, true, "")})
    end
  end

  # A line that is longer than :packet_size is an error, and one that is longer
  # than the buffer only if it does not fit into that first.
  defp limits do
    IO.puts("limits")

    for size <- [0, 2, 3, 5, 6, 4_294_967_295], buffer <- [2, 4, 5, 100] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: :line, packet_size: size, buffer: buffer)
      :ok = :gen_tcp.send(client, "ab\nabcd\n\nabcde\n!\n")
      IO.inspect({size, buffer, read_lines(accepted, false, "")})
    end

    # Without a delimiter too, once there are more bytes than that.
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: :line, packet_size: 5)
    :ok = :gen_tcp.send(client, "12345")
    IO.inspect(:gen_tcp.recv(accepted, 0, 1))
    :ok = :gen_tcp.send(client, "6")
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:gen_tcp.send(accepted, "x"))
  end

  # OTP drops what comes after the last line.
  defp ends do
    IO.puts("ends")

    for data <- ["", "part", "line\n", "line\npart"], active <- [false, true] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: :line, active: active)
      :ok = :gen_tcp.send(client, data)
      :ok = :gen_tcp.close(client)

      first = if active, do: next(accepted), else: :gen_tcp.recv(accepted, 0, @timeout)
      is_line = match?({_tag, "line\n"}, first)
      IO.inspect({data, first})
      if is_line and active, do: IO.inspect(next(accepted)), else: nil
      if is_line and not active, do: IO.inspect(:gen_tcp.recv(accepted, 0, @timeout)), else: nil
      IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    end
  end

  defp active do
    IO.puts("active")
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: :line, packet_size: 10)
    :ok = :gen_tcp.send(client, "one\ntwo\nthree\nfour\nfive\nmuch too long\nsix\n")

    # What has arrived already comes before the call returns.
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :inet.setopts(accepted, active: :once)
    IO.inspect({now(accepted), now(accepted)})
    :ok = :inet.setopts(accepted, active: 1)
    IO.inspect({now(accepted), now(accepted), now(accepted)})
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :inet.setopts(accepted, active: true)
    IO.inspect({now(accepted), now(accepted)})
    :ok = :gen_tcp.send(client, "seven\n")
    IO.inspect({next(accepted), next(accepted), now(accepted)})

    # A limit that changes in time counts for a line that has arrived.
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: :line, packet_size: 4, active: true)
    :ok = :gen_tcp.send(client, "one\ntoo long\ntwo\npart")
    IO.inspect({next(accepted), now(accepted)})
    :ok = :inet.setopts(accepted, packet_size: 9)
    IO.inspect(now(accepted))
    :ok = :gen_tcp.send(client, " of it\n")
    IO.inspect(for _message <- 1..4, do: next(accepted))
  end

  # A header line, a body with its length, and a trailer of raw bytes, all of
  # which arrive together.
  defp protocol do
    IO.puts("protocol")
    {client, accepted} = pair()
    data = ["PUT key\n", <<0, 5, "a\nb\nc", 0, 0, 0, 3, "end">>, "raw\nbytes"]
    :ok = :gen_tcp.send(client, data)
    :ok = :inet.setopts(accepted, packet: :line)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :inet.setopts(accepted, packet: 2)
    IO.inspect(for _packet <- 1..3, do: :gen_tcp.recv(accepted, 0, @timeout))
    :ok = :inet.setopts(accepted, packet: :raw)
    IO.inspect(:gen_tcp.recv(accepted, 4, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :gen_tcp.send(client, ["again", <<3, "one">>, "line\n"])
    IO.inspect(:gen_tcp.recv(accepted, 5, @timeout))
    :ok = :inet.setopts(accepted, packet: 1)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :inet.setopts(accepted, packet: :line)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
  end

  defp active_protocol do
    IO.puts("active protocol")
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: :line, active: :once)
    :ok = :gen_tcp.send(client, ["PUT key\n", <<0, 5, "a\nb\nc">>, "raw\nbytes"])
    IO.inspect(next(accepted))
    IO.inspect(:inet.setopts(accepted, packet: 2, active: :once))
    IO.inspect(next(accepted))
    IO.inspect(:inet.setopts(accepted, packet: :raw, active: :once))
    IO.inspect(next(accepted))
    IO.inspect(:inet.getopts(accepted, [:active, :packet]))
  end

  # OTP remembers how much of a packet is left after a read without any time,
  # and forgets it when a timer runs out.
  defp lengths_left do
    IO.puts("lengths left")

    for timeout <- [0, 1] do
      {client, accepted} = pair()
      :ok = :gen_tcp.send(client, <<"!", 0, 0, 0, 5, "ab">>)
      IO.inspect(:gen_tcp.recv(accepted, 1, @timeout))
      :ok = :inet.setopts(accepted, packet: 4)
      # The first read takes the bytes, and the second knows the length.
      IO.inspect(:gen_tcp.recv(accepted, 0, 1))
      IO.inspect(:gen_tcp.recv(accepted, 0, timeout))
      :ok = :inet.setopts(accepted, packet: :raw)
      IO.inspect({timeout, :gen_tcp.recv(accepted, 0, 0)})
      :ok = :gen_tcp.send(client, "cdefg")
      IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
      IO.inspect(:gen_tcp.recv(accepted, 0, 1))
    end

    # It also remembers it for a socket that becomes active.
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, <<"!", 0, 0, 0, 5, "ab">>)
    IO.inspect(:gen_tcp.recv(accepted, 1, @timeout))
    :ok = :inet.setopts(accepted, packet: 4)
    IO.inspect(:gen_tcp.recv(accepted, 0, 1))
    IO.inspect(:gen_tcp.recv(accepted, 0, 0))
    :ok = :inet.setopts(accepted, packet: :raw, active: true)
    IO.inspect(now(accepted))
    :ok = :gen_tcp.send(client, "cdefg")
    IO.inspect({next(accepted), next(accepted)})

    # A length counts even if the bytes are lines by the time that they arrive.
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, "!ab")
    IO.inspect(:gen_tcp.recv(accepted, 1, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 4, 0))
    :ok = :inet.setopts(accepted, packet: :line)
    :ok = :gen_tcp.send(client, "\nc\nd\n")
    IO.inspect(for _line <- 1..3, do: :gen_tcp.recv(accepted, 0, 100))

    # Not all that there is may be known to be too little yet.
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, "abc")
    :ok = :gen_tcp.close(client)
    IO.inspect(:gen_tcp.recv(accepted, 1, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 9, 0))
    IO.inspect(:gen_tcp.recv(accepted, 9, @timeout))
  end

  # The new packet type counts at once, also for the start of a packet of the
  # old one.
  defp changes_while_active do
    IO.puts("changes while active")
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: :line, active: true)
    :ok = :gen_tcp.send(client, <<"line\n", 1, "a", 1, "b", 2, "c">>)
    IO.inspect(next(accepted))
    :ok = :inet.setopts(accepted, packet: 1)
    IO.inspect(for _message <- 1..3, do: now(accepted))
    :ok = :inet.setopts(accepted, packet_size: 1)
    IO.inspect(now(accepted))
    :ok = :inet.setopts(accepted, packet: 0)
    IO.inspect(for _message <- 1..2, do: now(accepted))
    :ok = :gen_tcp.send(client, "raw")
    IO.inspect(next(accepted))
    IO.inspect(:inet.getopts(accepted, [:active, :packet, :packet_size]))

    # With a count, the packets that it gives count too.
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: :line, active: 3)
    :ok = :gen_tcp.send(client, <<"line\n", 1, "a", 1, "b", 1, "c">>)
    IO.inspect(next(accepted))
    :ok = :inet.setopts(accepted, packet: 1)
    IO.inspect(for _message <- 1..4, do: now(accepted))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
  end

  # A socket that becomes active in the same call gets only the packets that
  # have arrived, and hears of one that is too long later.
  defp changes_as_it_starts do
    IO.puts("changes as it starts")

    for active <- [:once, 1, 4, true] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: :line, packet_size: 4)
      :ok = :gen_tcp.send(client, <<"one\n", 8, "too long", 2, "ok">>)
      IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
      IO.inspect({active, :inet.setopts(accepted, packet: 1, active: active)})
      IO.inspect({now(accepted), :inet.getopts(accepted, [:active])})
      :ok = :gen_tcp.send(client, "?")
      IO.inspect({next(accepted), next(accepted), now(accepted)})
    end

    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: :line)
    :ok = :gen_tcp.send(client, <<"one\n", 3, "two", 5, "three", 4, "four", 9, "part">>)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:inet.setopts(accepted, active: 2, packet: 1))
    IO.inspect(for _message <- 1..4, do: now(accepted))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
  end

  # One process waits while another one changes the option.
  defp another_process do
    IO.puts("another process")
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: 2)
    main = self()

    {_reader, down} =
      spawn_monitor(fn ->
        IO.inspect(:gen_tcp.recv(accepted, 0, 1))
        send(main, :reading)
        IO.inspect(read_when_free(accepted, {:error, :ealready}))
      end)

    receive(do: (:reading -> :ok))
    until_busy(accepted, {:error, :timeout})
    :ok = :inet.setopts(accepted, packet: :line)
    :ok = :gen_tcp.send(client, <<0, 9, "line\n">>)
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

  defp values do
    IO.puts("values")
    {client, accepted} = pair()
    IO.inspect(:inet.getopts(client, [:packet, :packet_size]))
    IO.inspect(:inet.setopts(client, packet: :raw))
    IO.inspect(:inet.getopts(client, [:packet]))
    IO.inspect(:inet.setopts(client, packet: 1, packet_size: 5, line_delimiter: ?x))
    IO.inspect(:inet.getopts(client, [:packet_size, :mode, :packet]))
    IO.inspect(:inet.setopts(client, packet: 2))
    IO.inspect(:inet.getopts(client, [:packet]))
    IO.inspect(:inet.setopts(client, packet: 4))
    IO.inspect(:inet.getopts(client, [:packet]))
    # The first of several stays.
    IO.inspect(:inet.setopts(client, packet: :line, packet: 4))
    IO.inspect(:inet.getopts(client, [:packet, :packet]))

    for size <- [
          0,
          2_147_483_648,
          4_294_967_295,
          4_294_967_296,
          4_294_967_301,
          99_999_999_999_999_999_999_999
        ] do
      IO.inspect(
        {:inet.setopts(client, packet_size: size), :inet.getopts(client, [:packet_size])}
      )
    end

    # OTP sets the delimiter, but does not tell it.
    IO.inspect(:inet.getopts(client, [:line_delimiter]))
    IO.inspect(:inet.getopts(client, [:packet, :line_delimiter]))

    {:ok, [packet: packet, packet_size: packet_size]} =
      :inet.getopts(accepted, [:packet, :packet_size])

    IO.inspect({packet, packet_size})

    # They stay when the connection has ended.
    :ok = :gen_tcp.close(accepted)
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    IO.inspect({:inet.setopts(client, packet: 1), :inet.getopts(client, [:packet])})
    :ok = :gen_tcp.close(client)
    IO.inspect({:inet.setopts(client, packet: 1), :inet.getopts(client, [:packet])})
  end

  # One bad value changes nothing.
  defp refused do
    IO.puts("refused")
    {client, _accepted} = pair()
    IO.inspect(:inet.setopts(client, packet: 1, packet: 3))
    IO.inspect(:inet.setopts(client, packet: -1, packet: 1))
    IO.inspect(:inet.setopts(client, packet: :lines, packet: 1))
    IO.inspect(:inet.setopts(client, packet: "line", packet: 1))
    IO.inspect(:inet.setopts(client, packet: 1.0, packet: 1))
    IO.inspect(:inet.setopts(client, packet: nil, packet: 1))

    for number <- [0, 1, 2, 3, 4, 5, 256, -1, 4_294_967_296, 99_999_999_999_999_999_999_999] do
      IO.inspect(
        {number, :inet.setopts(client, packet: number), :inet.getopts(client, [:packet])}
      )
    end

    for value <- [-1, -99_999_999_999_999_999_999_999, :infinity, nil, 1.0, "5", [5]] do
      IO.inspect({value, :inet.setopts(client, packet: 1, packet_size: value)})
    end

    for value <- [:lf, nil, 1.0, "\n", ~c"\n"] do
      IO.inspect({value, :inet.setopts(client, packet: 1, line_delimiter: value)})
    end

    IO.inspect(:inet.getopts(client, [:packet, :packet_size]))
  end

  # An accepted socket starts with the packets of its listener, but not with its
  # delimiter.
  defp inheritance do
    IO.puts("inheritance")

    {:ok, listener} =
      :gen_tcp.listen(0, [
        :binary,
        active: false,
        ip: @ip,
        packet: 2,
        packet_size: 9,
        packet: :line
      ])

    {:ok, port} = :inet.port(listener)
    IO.inspect(:inet.getopts(listener, [:packet, :packet_size]))
    :ok = :inet.setopts(listener, line_delimiter: ?;)
    {:ok, first_client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, first} = :gen_tcp.accept(listener, @timeout)
    :ok = :gen_tcp.send(first_client, "a;b\n;")
    IO.inspect(:inet.getopts(first, [:packet, :packet_size]))
    IO.inspect(:gen_tcp.recv(first, 0, @timeout))
    :ok = :inet.setopts(listener, packet: 1, packet_size: 3, active: :once)
    {:ok, second_client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, second} = :gen_tcp.accept(listener, @timeout)
    IO.inspect(:inet.getopts(second, [:packet, :packet_size]))
    IO.inspect(:inet.getopts(first, [:packet, :packet_size]))
    :ok = :gen_tcp.send(second_client, <<3, "abc", 4, "abcd">>)
    IO.inspect(next(second))
    IO.inspect(:gen_tcp.recv(second, 0, @timeout))
  end

  # Only the program knows the packet type here. The native one stops for a type
  # that it does not have.
  defp named(name) do
    IO.puts("named")
    {client, accepted} = pair()
    IO.inspect(:inet.setopts(client, packet: packet_type(name)))
    IO.inspect(:inet.setopts(accepted, packet: other_type(name)))
    IO.inspect(:inet.getopts(client, [:packet]))

    # As a program does that changes it for a while.
    for socket <- [client, accepted] do
      {:ok, [packet: before]} = :inet.getopts(socket, [:packet])
      :ok = :inet.setopts(socket, packet: 4)

      IO.inspect(
        {before, :inet.setopts(socket, packet: before), :inet.getopts(socket, [:packet])}
      )
    end
  end

  defp packet_type("http"), do: :http
  defp packet_type("asn1"), do: :asn1
  defp packet_type(_none), do: :line

  defp other_type(nil), do: :lines
  defp other_type(_name), do: :raw

  # OTP keeps them for a UDP socket too, where they do nothing.
  defp datagrams do
    IO.puts("datagrams")
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(socket)
    IO.inspect(:inet.getopts(socket, [:packet, :packet_size]))
    IO.inspect(:inet.setopts(socket, packet: 2, packet_size: 3, line_delimiter: ?;))
    IO.inspect(:inet.setopts(socket, packet: 3))
    IO.inspect(:inet.setopts(socket, packet_size: -3))
    IO.inspect(:inet.getopts(socket, [:packet, :packet_size]))
    IO.inspect(:inet.getopts(socket, [:line_delimiter]))
    IO.inspect(:gen_udp.send(socket, @ip, port, "datagram"))
    {:ok, {_address, _port, data}} = :gen_udp.recv(socket, 0, @timeout)
    IO.inspect(data)
  end

  # All lines up to the one that ends the data, or an error.
  defp read_lines(_socket, _active, "!\n"), do: []

  defp read_lines(socket, active, last) do
    line = if active, do: next(socket), else: :gen_tcp.recv(socket, 0, @timeout)
    read_line(line, socket, active, last)
  end

  defp read_line({:error, reason}, _socket, _active, _last), do: [Atom.to_string(reason)]
  defp read_line({:tcp_error, reason}, _socket, _active, _last), do: [Atom.to_string(reason)]

  defp read_line({_tag, data}, socket, active, last) do
    [data | read_lines(socket, active, tail(last, data))]
  end

  # The end of the data so far, as the last line may be cut.
  defp tail(last, data) do
    data = last <> data
    if String.ends_with?(data, "!\n"), do: "!\n", else: data
  end

  defp sizes(socket), do: size(:gen_tcp.recv(socket, 0, @timeout), socket)

  defp size({:ok, "!\n"}, _socket), do: []
  defp size({:ok, data}, socket), do: [byte_size(data) | sizes(socket)]

  defp next(socket), do: message(socket, @timeout)

  # A message that is there already.
  defp now(socket), do: message(socket, 0)

  defp message(socket, timeout) do
    receive do
      {:tcp, ^socket, data} -> {:tcp, data}
      {:tcp_error, ^socket, reason} -> {:tcp_error, reason}
      {:tcp_closed, ^socket} -> {:tcp_closed, :none}
      {:tcp_passive, ^socket} -> {:tcp_passive, :none}
    after
      timeout -> {:nothing, :none}
    end
  end

  defp await(down) do
    receive do
      {:DOWN, ^down, :process, _process, reason} -> :normal = reason
    end
  end

  defp pair do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {client, accepted}
  end
end
