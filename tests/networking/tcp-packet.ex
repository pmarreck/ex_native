# TCP sockets with a :packet option of 1, 2 or 4, which put the length of what
# they send before it and take what they receive apart again. tcp-lines.ex covers
# lines and changes of the option.
defmodule NativeTcpPacket do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    round_trips()
    headers()
    fragments()
    coalesced()
    lengths()
    ends()
    limits()
    large_lengths()
    small_buffers()
    active()
    counts()
    rejected_later()
    rejected_at_once()
    keeps_going()
    silent_after_rejection()
    active_ends()
    waiting_senders()
    server()
  end

  # Diagnosed for the options.
  def http_client, do: :gen_tcp.connect(@ip, 1, [:binary, active: false, packet: :http_bin])
  def http_listener, do: :gen_tcp.listen(0, [:binary, active: false, packet: :httph])
  def other_packet, do: :gen_tcp.listen(0, [:binary, active: false, packet: 3])
  def asn1_packet, do: :gen_tcp.connect(@ip, 1, [:binary, active: false, packet: :asn1])
  def negative_size, do: :gen_tcp.listen(0, [:binary, active: false, packet_size: -1])

  # Both ends have the option.
  defp round_trips do
    IO.puts("round trips")

    for width <- [1, 2, 4] do
      {client, accepted} = framed(width)

      for data <- ["hello", "", "a", "line\n", <<0, 1, 2, 3>>] do
        :ok = :gen_tcp.send(client, data)
        IO.inspect({width, :gen_tcp.recv(accepted, 0, @timeout)})
      end

      # Iodata is one packet.
      IO.inspect(:gen_tcp.send(accepted, ["io", [?l, "ist"], [] | "!"]))
      IO.inspect(:gen_tcp.send(accepted, []))
      IO.inspect(:gen_tcp.recv(client, 0))
      IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      large = :binary.copy("0123456789", 6_500)

      if width > 1 do
        :ok = :gen_tcp.send(client, large)
        {:ok, received} = :gen_tcp.recv(accepted, 0, @timeout)
        IO.inspect({byte_size(received), received == large})
      else
        nil
      end

      IO.inspect(:gen_tcp.close(client))
      IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    end
  end

  # What goes over the wire. OTP sends data that is too long for its header
  # anyway, with the low bytes of the length, and :packet_size limits only what a
  # socket receives.
  defp headers do
    IO.puts("headers")

    for width <- [0, 1, 2, 4], size <- [0, 1, 255, 256, 300, 65_535, 65_536, 65_540] do
      {client, accepted} = pair()
      :ok = set_packet(client, width)
      :ok = :inet.setopts(client, packet_size: 10)
      result = :gen_tcp.send(client, :binary.copy("x", size))
      :ok = :gen_tcp.close(client)
      wire = read_all(accepted, "")
      IO.inspect({width, size, result, byte_size(wire), binary_part(wire, 0, min(width, 4))})
    end

    # A line is up to the program.
    {client, accepted} = pair()
    :ok = :inet.setopts(client, packet: :line, packet_size: 3)
    IO.inspect(:gen_tcp.send(client, "no line"))
    IO.inspect(:gen_tcp.send(client, ""))
    IO.inspect(:gen_tcp.recv(accepted, 7, @timeout))
  end

  # A packet that arrives one byte at a time.
  defp fragments do
    IO.puts("fragments")

    for width <- [1, 2, 4], waits <- [true, false] do
      {client, accepted} = pair()
      :ok = :inet.setopts(client, nodelay: true)
      :ok = set_packet(accepted, width)
      if not waits, do: :ok = :inet.setopts(accepted, active: true), else: nil
      main = self()

      {sender, down} =
        spawn_monitor(fn ->
          for <<byte <- packet(width, "in parts") <> packet(width, "") <> packet(width, "end")>> do
            :ok = :gen_tcp.send(client, <<byte>>)
          end

          send(main, :sent)
          receive(do: (:close -> :gen_tcp.close(client)))
        end)

      for _packet <- 1..3 do
        IO.inspect(
          {width, if(waits, do: :gen_tcp.recv(accepted, 0, @timeout), else: next(accepted))}
        )
      end

      receive(do: (:sent -> :ok))
      send(sender, :close)
      await(down)
      IO.inspect(if waits, do: :gen_tcp.recv(accepted, 0, @timeout), else: next(accepted))
    end
  end

  # Packets that arrive together, and the start of one that takes longer.
  defp coalesced do
    IO.puts("coalesced")

    for width <- [1, 2, 4] do
      {client, accepted} = pair()
      :ok = set_packet(accepted, width)
      <<first::binary-size(3), rest::binary>> = packet(width, "fourth")
      data = [packet(width, "one"), packet(width, ""), packet(width, "three"), first]
      :ok = :gen_tcp.send(client, data)
      for _packet <- 1..3, do: IO.inspect({width, :gen_tcp.recv(accepted, 0, @timeout)})
      IO.inspect(:gen_tcp.recv(accepted, 0, 0))
      IO.inspect(:gen_tcp.recv(accepted, 0, 1))
      :ok = :gen_tcp.send(client, rest)
      IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    end
  end

  # A read of a packet takes no length.
  defp lengths do
    IO.puts("lengths")
    {client, accepted} = framed(2)
    :ok = :gen_tcp.send(client, "hello")
    IO.inspect(:gen_tcp.recv(accepted, 5))
    IO.inspect(:gen_tcp.recv(accepted, 1, 0))
    IO.inspect(:gen_tcp.recv(accepted, 100_000_000, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :gen_tcp.close(client)
    IO.inspect(:gen_tcp.recv(accepted, 1, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 1, @timeout))
    :ok = :gen_tcp.close(accepted)
    IO.inspect(:gen_tcp.recv(accepted, 1, @timeout))
  end

  # OTP drops part of a packet when the connection ends.
  defp ends do
    IO.puts("ends")

    for data <- [
          <<>>,
          <<0>>,
          <<0, 4>>,
          <<0, 4, "abc">>,
          <<0, 2, "hi", 0>>,
          <<0, 2, "hi", 0, 3, "ab">>
        ],
        stays <- [false, true] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: 2, exit_on_close: not stays)
      :ok = :gen_tcp.send(client, data)
      :ok = :gen_tcp.close(client)
      reads = for _read <- 1..3, do: :gen_tcp.recv(accepted, 0, @timeout)
      IO.inspect({data, stays, reads})
    end
  end

  # The limit counts the bytes after the header.
  defp limits do
    IO.puts("limits")

    for width <- [1, 2, 4], size <- [0, 3, 4, 5, 4_294_967_295, 4_294_967_300] do
      {client, accepted} = pair()
      :ok = set_packet(accepted, width)
      :ok = :inet.setopts(accepted, packet_size: size)

      data = [
        packet(width, "four"),
        packet(width, ""),
        packet(width, "five!"),
        packet(width, "x")
      ]

      :ok = :gen_tcp.send(client, data)
      IO.inspect({width, size, reads(accepted, 4)})
      IO.inspect(:gen_tcp.send(accepted, "x"))
    end

    # Without :exit_on_close, only what had arrived is lost.
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: 1, packet_size: 3, exit_on_close: false)
    :ok = :gen_tcp.send(client, [packet(1, "ok"), packet(1, "long"), packet(1, "lost")])
    IO.inspect(reads(accepted, 2))
    :ok = :gen_tcp.send(client, packet(1, "new"))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :gen_tcp.close(client)
    IO.inspect(reads(accepted, 2))
  end

  # OTP counts in 31 bits.
  defp large_lengths do
    IO.puts("large lengths")

    for length <- [0x7FFFFFFB, 0x7FFFFFFC, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: 4)
      :ok = :gen_tcp.send(client, <<length::32, "abc">>)
      if length == 0x7FFFFFFB, do: :ok = :gen_tcp.close(client), else: nil
      IO.inspect({length, :gen_tcp.recv(accepted, 0, @timeout)})
    end
  end

  # A buffer must have room for the header, unless :packet_size makes it larger.
  defp small_buffers do
    IO.puts("small buffers")

    for buffer <- [1, 3, 4, 5], size <- [0, 3, 4, 100] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: 4, buffer: buffer, packet_size: size)
      :ok = :gen_tcp.send(client, [packet(4, "abc"), packet(4, ""), packet(4, "x")])
      IO.inspect({buffer, size, reads(accepted, 3)})
    end

    # A packet that is larger than the buffer comes at once if it is there.
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: 4, buffer: 4)
    long = :binary.copy("long", 5_000)
    :ok = :gen_tcp.send(client, [packet(4, "short"), packet(4, long)])
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    # A native process that has not waited for a long time could not read now.
    Process.sleep(1)
    :ok = :inet.setopts(accepted, active: :once)
    IO.inspect(now(accepted) == {:tcp, long})
  end

  defp active do
    IO.puts("active")

    for width <- [1, 2, 4] do
      {client, accepted} = framed(width)

      for data <- ["one", "", "three"] do
        :ok = :inet.setopts(accepted, active: :once)
        :ok = :gen_tcp.send(client, data)
        IO.inspect({width, next(accepted), mode(accepted)})
      end

      # Packets that arrive together are one message each.
      :ok = :inet.setopts(client, packet: :raw)
      :ok = :gen_tcp.send(client, [packet(width, "a"), packet(width, "b"), packet(width, "c")])

      for _packet <- 1..3 do
        IO.inspect(mode(accepted))
        IO.inspect(now(accepted))
        :ok = :inet.setopts(accepted, active: :once)
        IO.inspect(next(accepted))
      end

      # They all come before the socket can become passive again.
      :ok = :inet.setopts(accepted, active: true)
      :ok = :gen_tcp.send(client, [packet(width, "d"), packet(width, "e"), packet(width, "f")])
      IO.inspect(next(accepted))
      :ok = :inet.setopts(accepted, active: false)
      IO.inspect(for _message <- 1..3, do: now(accepted))
      IO.inspect(:gen_tcp.recv(accepted, 0, 0))

      # What has arrived already comes before the call returns.
      :ok = :gen_tcp.send(client, [packet(width, "g"), packet(width, "h"), packet(width, "i")])
      IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
      :ok = :inet.setopts(accepted, active: true)
      IO.inspect(for _message <- 1..3, do: now(accepted))
      IO.inspect(:gen_tcp.recv(accepted, 0, 0))
      :ok = :gen_tcp.close(client)
      IO.inspect(next(accepted))
    end
  end

  # Each packet counts, and not each read.
  defp counts do
    IO.puts("counts")
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: 2, active: 2)
    packets = for number <- 1..5, do: packet(2, "number #{number}")
    :ok = :gen_tcp.send(client, packets)
    IO.inspect(for _message <- 1..3, do: next(accepted))
    IO.inspect({mode(accepted), now(accepted)})
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:inet.setopts(accepted, active: 3))
    IO.inspect(for _message <- 1..3, do: now(accepted))
    IO.inspect(mode(accepted))
    :ok = :gen_tcp.send(client, packet(2, ""))
    IO.inspect(for _message <- 1..2, do: next(accepted))
    IO.inspect(mode(accepted))
  end

  # After a good packet, OTP looks at one that is too long only when more
  # arrives.
  defp rejected_later do
    IO.puts("rejected later")

    for stays <- [false, true], ends <- [false, true] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: 2, packet_size: 4, exit_on_close: not stays)
      :ok = :inet.setopts(accepted, active: true)
      :ok = :gen_tcp.send(client, [packet(2, "good"), packet(2, "too long")])
      IO.inspect(next(accepted))
      IO.inspect({mode(accepted), now(accepted)})
      if ends, do: :ok = :gen_tcp.close(client), else: :ok = :gen_tcp.send(client, "!")
      IO.inspect({next(accepted), next(accepted), mode(accepted)})
      IO.inspect(:gen_tcp.recv(accepted, 0, 0))
    end
  end

  # A socket that asks for one packet at a time is told at once.
  defp rejected_at_once do
    IO.puts("rejected at once")

    for count <- [:once, 1, 4] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: 1, packet_size: 4)
      :ok = :gen_tcp.send(client, [packet(1, "good"), packet(1, "too long")])
      IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
      IO.inspect(:inet.setopts(accepted, active: count))
      IO.inspect({now(accepted), now(accepted), now(accepted)})
      IO.inspect(:gen_tcp.send(accepted, "x"))
      IO.inspect(:inet.setopts(accepted, active: count))
    end

    # One that arrives alone is refused as soon as its header is there.
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: 4, packet_size: 4, active: true)
    :ok = :gen_tcp.send(client, <<0, 0, 0, 5>>)
    IO.inspect({next(accepted), next(accepted)})
  end

  # A socket without :exit_on_close can go on after it was told.
  defp keeps_going do
    IO.puts("keeps going")
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: 1, packet_size: 4, exit_on_close: false)
    :ok = :inet.setopts(accepted, active: true)
    :ok = :gen_tcp.send(client, packet(1, "too long"))
    IO.inspect({next(accepted), next(accepted), mode(accepted)})
    :ok = :inet.setopts(accepted, active: false)
    :ok = :gen_tcp.send(client, packet(1, "next"))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :inet.setopts(accepted, active: :once)
    :ok = :gen_tcp.send(client, packet(1, "last"))
    IO.inspect(next(accepted))
    IO.inspect(:gen_tcp.send(accepted, "still open"))
    IO.inspect(:gen_tcp.recv(client, 11, @timeout))
  end

  # With a count, OTP does not even look again after a good packet and one that
  # is too long, until the program changes :active.
  defp silent_after_rejection do
    IO.puts("silent after a rejection")
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: 1, packet_size: 4)
    data = [packet(1, "one"), packet(1, "two"), packet(1, "too long")]
    :ok = :gen_tcp.send(client, data)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = :inet.setopts(accepted, active: 5)
    IO.inspect({now(accepted), now(accepted), mode(accepted)})
    :ok = :gen_tcp.send(client, "more")
    :ok = :gen_tcp.close(client)
    # Another socket hears of what comes after that.
    {other_client, other} = pair()
    :ok = :inet.setopts(other, active: true)
    :ok = :gen_tcp.send(other_client, "ping")
    IO.inspect({next(other), now(accepted)})
    IO.inspect({:inet.setopts(accepted, packet: :raw), now(accepted), now(accepted)})
    IO.inspect({:inet.setopts(accepted, active: false), :gen_tcp.recv(accepted, 0, @timeout)})
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
  end

  defp active_ends do
    IO.puts("active ends")

    for data <- [<<>>, <<0>>, <<0, 4, "abc">>, <<0, 2, "hi", 0, 3, "ab">>] do
      {client, accepted} = pair()
      :ok = :inet.setopts(accepted, packet: 2, active: true)
      :ok = :gen_tcp.send(client, data)
      :ok = :gen_tcp.close(client)
      first = next(accepted)
      IO.inspect({data, first, if(elem(first, 0) == :tcp, do: next(accepted), else: :none)})
    end
  end

  # Packets of several processes do not mix, even while they wait for the peer.
  defp waiting_senders do
    IO.puts("waiting senders")
    {client, accepted} = framed(4)

    senders =
      for number <- 1..8 do
        spawn_monitor(fn ->
          for round <- 1..20 do
            :ok = :gen_tcp.send(client, :binary.copy(<<number, round>>, 50_000 + number * round))
          end
        end)
      end

    received = for _packet <- 1..160, do: whole_packet(accepted)
    for {_sender, down} <- senders, do: await(down)
    IO.inspect(Enum.sort(received) == for(number <- 1..8, round <- 1..20, do: {number, round}))
    # Each sender's come in order.
    IO.inspect(for number <- 1..8, do: Enum.filter(received, &(elem(&1, 0) == number)) |> hd())
  end

  defp whole_packet(socket) do
    {:ok, <<number, round, _rest::binary>> = data} = :gen_tcp.recv(socket, 0, @timeout)
    ^data = :binary.copy(<<number, round>>, 50_000 + number * round)
    {number, round}
  end

  # A server with four bytes of length, as many protocols have it, and clients
  # that send requests ahead.
  defp server do
    IO.puts("server")

    {:ok, listener} =
      :gen_tcp.listen(0, [:binary, packet: 4, packet_size: 1_000, active: false, ip: @ip])

    {:ok, port} = :inet.port(listener)

    spawn(fn ->
      for _connection <- 1..6 do
        {:ok, socket} = :gen_tcp.accept(listener, @timeout)
        handler = spawn(fn -> receive(do: (:ready -> serve(socket, 0))) end)
        :ok = :gen_tcp.controlling_process(socket, handler)
        send(handler, :ready)
      end
    end)

    main = self()

    for client <- 1..6 do
      spawn(fn ->
        {:ok, socket} = :gen_tcp.connect(@ip, port, [:binary, packet: 4, active: false])
        for request <- 1..50, do: :ok = :gen_tcp.send(socket, "#{client}:#{request}")
        replies = for _request <- 1..50, do: :gen_tcp.recv(socket, 0, @timeout)
        :ok = :gen_tcp.send(socket, :binary.copy("x", if(client > 3, do: 1_001, else: 1_000)))

        send(
          main,
          {client, List.first(replies), List.last(replies),
           :gen_tcp.recv(socket, 0, @timeout) |> size()}
        )
      end)
    end

    for client <- 1..6 do
      receive do
        {^client, first, last, long} -> IO.inspect({client, first, last, long})
      end
    end
  end

  defp size({:ok, data}), do: byte_size(data)
  defp size({:error, reason}), do: reason

  defp serve(socket, count) do
    :ok = :inet.setopts(socket, active: :once)

    receive do
      {:tcp, ^socket, request} ->
        :ok = :gen_tcp.send(socket, [Integer.to_string(count), " ", request])
        serve(socket, count + 1)

      {:tcp_error, ^socket, reason} ->
        # The connection has ended by the time that the program knows.
        {reason, :gen_tcp.send(socket, "late")}

      {:tcp_closed, ^socket} ->
        :ok
    end
  end

  defp reads(_socket, 0), do: []

  defp reads(socket, count), do: read(:gen_tcp.recv(socket, 0, @timeout), socket, count)

  defp read({:ok, data}, socket, count), do: [data | reads(socket, count - 1)]
  defp read({:error, reason}, _socket, _count), do: [Atom.to_string(reason)]

  defp read_all(socket, data) do
    case :gen_tcp.recv(socket, 0, @timeout) do
      {:ok, more} -> read_all(socket, data <> more)
      _ -> data
    end
  end

  defp packet(width, data) do
    bits = width * 8
    <<byte_size(data)::size(bits)>> <> data
  end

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

  defp mode(socket), do: :inet.getopts(socket, [:active])

  defp await(down) do
    receive do
      {:DOWN, ^down, :process, _process, reason} -> :normal = reason
    end
  end

  defp set_packet(socket, 0), do: :inet.setopts(socket, packet: 0)
  defp set_packet(socket, 1), do: :inet.setopts(socket, packet: 1)
  defp set_packet(socket, 2), do: :inet.setopts(socket, packet: 2)
  defp set_packet(socket, 4), do: :inet.setopts(socket, packet: 4)

  defp framed(1), do: accepted(listen(1), 1)
  defp framed(2), do: accepted(listen(2), 2)
  defp framed(4), do: accepted(listen(4), 4)

  defp pair, do: accepted(listen(0), 0)

  defp listen(0), do: :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
  defp listen(1), do: :gen_tcp.listen(0, [:binary, active: false, ip: @ip, packet: 1])
  defp listen(2), do: :gen_tcp.listen(0, [:binary, active: false, ip: @ip, packet: 2])
  defp listen(4), do: :gen_tcp.listen(0, [:binary, active: false, ip: @ip, packet: 4])

  defp accepted({:ok, listener}, width) do
    {:ok, port} = :inet.port(listener)
    {:ok, client} = connect(port, width)
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {client, accepted}
  end

  defp connect(port, 0), do: :gen_tcp.connect(@ip, port, [:binary, active: false, packet: :raw])
  defp connect(port, 1), do: :gen_tcp.connect(@ip, port, [:binary, active: false, packet: 1])
  defp connect(port, 2), do: :gen_tcp.connect(@ip, port, [:binary, active: false, packet: 2])
  defp connect(port, 4), do: :gen_tcp.connect(@ip, port, [:binary, active: false, packet: 4])
end
