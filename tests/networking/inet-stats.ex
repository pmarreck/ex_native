# What TCP and UDP sockets say that they have sent and received.
defmodule NativeInetStats do
  @ip {127, 0, 0, 1}
  @ip6 {0, 0, 0, 0, 0, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    fresh()
    raw()
    parts()
    framed()
    lines()
    averages()
    refused_packets()
    active()
    listeners()
    names()
    bad_names()
    endings()
    failed_sends()
    waiting()
    owners()
    datagrams(@ip)
    datagrams(@ip6)
    failed_datagrams()
    telemetry()
  end

  # Diagnosed for the target or the argument.
  def not_a_socket, do: :inet.getstat(:socket)
  def names_only, do: :inet.getstat(:socket, [:recv_oct])

  defp fresh do
    IO.puts("fresh")
    {client, accepted} = pair()
    IO.inspect(:inet.getstat(client))
    IO.inspect(:inet.getstat(accepted))
  end

  # Each read is one packet, however the bytes arrived.
  defp raw do
    IO.puts("raw")
    {client, accepted} = pair()
    for data <- ["hello", "", [?a, "bc" | "d"], []], do: :ok = :gen_tcp.send(client, data)
    show(client)
    # What has arrived does not count until the program reads it.
    show(accepted)
    IO.inspect(:gen_tcp.recv(accepted, 2, @timeout))
    show(accepted)
    IO.inspect(:gen_tcp.recv(accepted, 6, @timeout))
    show(accepted)
    :ok = :gen_tcp.send(client, "0123456789")
    IO.inspect(:gen_tcp.recv(accepted, 3, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    show(accepted)
    # Each direction has its own.
    :ok = :gen_tcp.send(accepted, "reply")
    {:ok, "reply"} = :gen_tcp.recv(client, 5, @timeout)
    show(client)
    show(accepted)
  end

  # A read that times out has no packet, and its bytes count later.
  defp parts do
    IO.puts("parts")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, "abc")
    IO.inspect(:gen_tcp.recv(accepted, 5, 20))
    show(accepted)
    :ok = :gen_tcp.send(client, "de")
    IO.inspect(:gen_tcp.recv(accepted, 5, @timeout))
    show(accepted)
    IO.inspect(:gen_tcp.recv(accepted, 0, 0))
    show(accepted)
  end

  # The length before a packet counts on both ends.
  defp framed do
    IO.puts("framed")

    for width <- [1, 2, 4] do
      {client, accepted} = pair()
      :ok = set_packet(client, width)
      :ok = set_packet(accepted, width)

      for data <- ["hello", "", :binary.copy("x", 200)] do
        :ok = :gen_tcp.send(client, data)
        {:ok, ^data} = :gen_tcp.recv(accepted, 0, @timeout)
        show(client)
        show(accepted)
      end

      # Packets that arrive together count one by one.
      :ok = :gen_tcp.send(client, "one")
      :ok = :gen_tcp.send(client, "three")
      {:ok, "one"} = :gen_tcp.recv(accepted, 0, @timeout)
      show(accepted)
      {:ok, "three"} = :gen_tcp.recv(accepted, 0, @timeout)
      show(accepted)
    end

    # Data that is too long for its length.
    {client, _accepted} = pair()
    :ok = set_packet(client, 1)
    :ok = :gen_tcp.send(client, :binary.copy("x", 300))
    show(client)
  end

  defp lines do
    IO.puts("lines")
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: :line)
    :ok = :inet.setopts(client, packet: :line)
    :ok = :gen_tcp.send(client, "one\n\nthree\nrest")

    for line <- ["one\n", "\n", "three\n"] do
      {:ok, ^line} = :gen_tcp.recv(accepted, 0, @timeout)
      show(accepted)
    end

    :ok = :gen_tcp.close(client)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    show(accepted)
  end

  # OTP keeps the averages as floats and reports their whole part.
  defp averages do
    IO.puts("averages")
    {client, accepted} = pair()
    {:ok, receiver} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
    {:ok, sender} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(receiver)

    for {seed, limit} <- [{1, 4}, {7, 50}, {42, 3_000}] do
      Enum.reduce(1..60, seed, fn step, seed ->
        seed = rem(seed * 48_271, 2_147_483_647)
        data = :binary.copy("x", rem(seed, limit) + 1)
        :ok = :gen_tcp.send(client, data)
        {:ok, ^data} = :gen_tcp.recv(accepted, byte_size(data), @timeout)
        :ok = :gen_udp.send(sender, @ip, port, data)
        {:ok, {_ip, _port, ^data}} = :gen_udp.recv(receiver, 0, @timeout)

        if rem(step, 4) == 0 do
          for socket <- [client, accepted], do: show(socket)
          for socket <- [sender, receiver], do: show_udp(socket)
        else
          nil
        end

        seed
      end)
    end
  end

  # A packet that the program does not get does not count.
  defp refused_packets do
    IO.puts("refused packets")
    {client, accepted} = pair()
    :ok = :inet.setopts(accepted, packet: 2, packet_size: 4)
    :ok = :gen_tcp.send(client, [<<0, 2>>, "ok", <<0, 9>>, "too long!"])
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    show(accepted)
  end

  defp active do
    IO.puts("active")
    {client, accepted} = pair()
    :ok = set_packet(client, 2)
    :ok = set_packet(accepted, 2)
    for data <- ["one", "", "three"], do: :ok = :gen_tcp.send(client, data)
    :ok = :inet.setopts(accepted, active: :once)
    IO.inspect(next(accepted))
    show(accepted)
    :ok = :inet.setopts(accepted, active: 2)
    for _message <- 1..3, do: IO.inspect(next(accepted))
    show(accepted)
    # What the owner has not taken yet counts too.
    :ok = :inet.setopts(accepted, active: true)
    :ok = :gen_tcp.send(client, "late")
    until(fn -> stat(accepted, :recv_cnt) == 4 end)
    show(accepted)
    IO.inspect(next(accepted))
    # The end of the connection closes the socket.
    :ok = :gen_tcp.close(client)
    IO.inspect(next(accepted))
    show(accepted)
  end

  # A listener has none, and those of its connections are their own.
  defp listeners do
    IO.puts("listeners")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    show(listener)
    {client, accepted} = accepted(listener)
    :ok = :gen_tcp.send(client, "first")
    {:ok, "first"} = :gen_tcp.recv(accepted, 5, @timeout)
    {_other, later} = accepted(listener)
    show(accepted)
    show(later)
    show(listener)
    :ok = :gen_tcp.close(listener)
    show(listener)
    show(accepted)
  end

  defp names do
    IO.puts("names")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, "hello")
    {:ok, "hello"} = :gen_tcp.recv(accepted, 5, @timeout)
    IO.inspect(:inet.getstat(accepted, []))
    IO.inspect(:inet.getstat(accepted, [:recv_cnt]))
    IO.inspect(:inet.getstat(client, [:send_pend, :send_oct, :recv_oct, :send_oct]))
    named = for name <- ["avg", "max"], do: String.to_atom("recv_" <> name)
    IO.inspect(:inet.getstat(accepted, named))

    for name <- [:send_oct, :send_cnt, :send_max, :send_avg, :send_pend] do
      IO.inspect(:inet.getstat(client, [name]))
    end
  end

  # OTP finds a bad name before it looks at the socket or at the end of the list.
  defp bad_names do
    IO.puts("bad names")
    {client, _accepted} = pair()
    {closed, _accepted} = pair()
    :ok = :gen_tcp.close(closed)
    {:ok, udp} = :gen_udp.open(0, [:binary, active: false, ip: @ip])

    for socket <- [client, closed] do
      IO.inspect(attempt(fn -> :inet.getstat(socket, []) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, [:recv_oct, :other]) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, [1]) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, ["recv_oct"]) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, [[:recv_oct]]) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, recv_oct: 1) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, [:recv_oct | :recv_cnt]) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, [:other | :recv_cnt]) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, :recv_oct) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, nil) end))
      IO.inspect(attempt(fn -> :inet.getstat(socket, "recv_oct") end))
    end

    IO.inspect(attempt(fn -> :inet.getstat(udp, [:recv_oct, :other]) end))
    IO.inspect(attempt(fn -> :inet.getstat(udp, {:recv_oct}) end))
  end

  defp attempt(call) do
    call.()
  rescue
    error in FunctionClauseError -> {:raised, Exception.message(error)}
  end

  # The end of the connection leaves them, and only a close takes them away.
  defp endings do
    IO.puts("endings")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, "bye")
    :ok = :gen_tcp.close(client)
    show(client)
    {:ok, "bye"} = :gen_tcp.recv(accepted, 3, @timeout)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    show(accepted)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    show(accepted)
    :ok = :gen_tcp.close(accepted)
    show(accepted)
    {:ok, udp} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
    :ok = :gen_udp.close(udp)
    show_udp(udp)
  end

  defp failed_sends do
    IO.puts("failed sends")
    {client, _accepted} = pair()
    :ok = :gen_tcp.shutdown(client, :write)
    IO.inspect(:gen_tcp.send(client, "late"))
    show(client)
    IO.inspect(:gen_tcp.send(client, "later"))
    show(client)
  end

  # Bytes that the system does not take yet, because the peer does not read.
  defp waiting do
    IO.puts("waiting")
    size = 20_000_000
    {client, accepted} = pair()
    data = :binary.copy("x", size)
    {_sender, down} = spawn_monitor(fn -> :ok = :gen_tcp.send(client, data) end)
    until(fn -> stat(client, :send_pend) > 0 end)
    IO.inspect(:inet.getstat(client, [:send_oct, :send_cnt, :send_max, :send_avg]))
    IO.inspect(stat(client, :send_pend) < size)
    {:ok, received} = :gen_tcp.recv(accepted, size, @timeout)
    IO.inspect(received == data)
    await(down)
    until(fn -> stat(client, :send_pend) == 0 end)
    show(client)
    show(accepted)
    more_senders(data)
    closed_senders(data)
  end

  # The first of those that wait for another sender counts at once. It leaves so
  # much to send that the others count only once it is their turn.
  defp more_senders(data) do
    {client, accepted} = pair()
    {_sender, down} = spawn_monitor(fn -> :ok = :gen_tcp.send(client, data) end)
    until(fn -> stat(client, :send_pend) > 0 end)
    {_sender, second} = spawn_monitor(fn -> :ok = :gen_tcp.send(client, "second") end)
    until(fn -> stat(client, :send_cnt) == 2 end)

    others =
      for data <- ["", "fourth"] do
        {_sender, other} = spawn_monitor(fn -> :ok = :gen_tcp.send(client, data) end)
        other
      end

    receive(after: (50 -> :ok))
    IO.inspect(:inet.getstat(client, [:send_oct, :send_cnt, :send_max, :send_avg]))
    {:ok, _data} = :gen_tcp.recv(accepted, byte_size(data) + 12, @timeout)
    for down <- [down, second | others], do: await(down)
    until(fn -> stat(client, :send_pend) == 0 end)
    show(client)
  end

  # A timeout that ends the connection leaves nothing to send.
  defp closed_senders(data) do
    {client, _accepted} = pair()
    :ok = :inet.setopts(client, send_timeout: 20, send_timeout_close: true)

    {_sender, down} =
      spawn_monitor(fn ->
        _ = :gen_tcp.send(client, data)
        _ = :gen_tcp.send(client, "")
        :ok
      end)

    await(down)
    until(fn -> stat(client, :send_pend) == 0 end)
    IO.inspect(:inet.getstat(client, [:send_oct, :send_max, :send_pend]))
  end

  # Another owner finds the same, and adds to them.
  defp owners do
    IO.puts("owners")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, "before")
    {:ok, "before"} = :gen_tcp.recv(accepted, 6, @timeout)

    {owner, down} =
      spawn_monitor(fn ->
        receive(do: (:go -> :ok))
        show(accepted)
        :ok = :inet.setopts(accepted, active: :once)
        IO.inspect(next(accepted))
        :ok = :gen_tcp.send(accepted, "from the owner")
        show(accepted)
      end)

    :ok = :gen_tcp.controlling_process(accepted, owner)
    show(accepted)
    :ok = :gen_tcp.send(client, "after it")
    send(owner, :go)
    await(down)
    # The socket closed with its owner.
    until(fn -> :inet.getstat(accepted) == {:error, :einval} end)
    IO.inspect(:gen_tcp.recv(client, 14, @timeout))
    show(client)
  end

  defp datagrams(ip) do
    IO.puts("datagrams")
    {:ok, sender} = open(ip)
    {:ok, receiver} = open(ip)
    {:ok, port} = :inet.port(receiver)
    show_udp(sender)

    for data <- ["one", "", "three", :binary.copy("x", 5_000)] do
      :ok = :gen_udp.send(sender, ip, port, data)
      {:ok, {^ip, _port, ^data}} = :gen_udp.recv(receiver, 0, @timeout)
      show_udp(sender)
      show_udp(receiver)
    end

    # The rest that the buffer cuts off does not count.
    :ok = :inet.setopts(receiver, buffer: 4)
    :ok = :gen_udp.send(sender, ip, port, "abcdefgh")
    {:ok, {_ip, _port, "abcd"}} = :gen_udp.recv(receiver, 0, @timeout)
    show_udp(receiver)

    :ok = :inet.setopts(receiver, buffer: 1_500, active: 2)
    for data <- ["first", "second", "third"], do: :ok = :gen_udp.send(sender, ip, port, data)
    for _message <- 1..3, do: IO.inspect(next_datagram(receiver))
    show_udp(receiver)
    IO.inspect(:gen_udp.recv(receiver, 0, 0) |> data())
    show_udp(receiver)
  end

  defp failed_datagrams do
    IO.puts("failed datagrams")
    {:ok, socket} = open(@ip)
    {:ok, port} = :inet.port(socket)
    IO.inspect(:gen_udp.send(socket, @ip, port, :binary.copy("x", 65_508)))
    show_udp(socket)
    IO.inspect(:gen_udp.send(socket, @ip, 0, "nowhere"))
    show_udp(socket)
    IO.inspect(:gen_udp.send(socket, @ip6, port, "other family"))
    show_udp(socket)
    IO.inspect(:gen_udp.recv(socket, 0, 0))
    show_udp(socket)
  end

  # What a server reports about a connection.
  defp telemetry do
    IO.puts("telemetry")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, "GET / HTTP/1.1\r\n\r\n")
    {:ok, _request} = :gen_tcp.recv(accepted, 18, @timeout)
    :ok = :gen_tcp.send(accepted, "HTTP/1.1 200 OK\r\n\r\n")

    case :inet.getstat(accepted) do
      {:ok, stats} ->
        IO.inspect(Keyword.get(stats, :recv_oct, 0) + Keyword.get(stats, :send_oct, 0))
        for {name, value} <- stats, value > 0, do: IO.puts("#{name}: #{value}")

      _ ->
        IO.puts("none")
    end
  end

  # The numbers alone. Those of a fresh socket have their names.
  defp show(socket), do: IO.puts(numbers(:inet.getstat(socket)))
  defp show_udp(socket), do: IO.puts(numbers(:inet.getstat(socket)))

  defp numbers({:ok, stats}),
    do: Enum.map_join(stats, " ", fn {_name, value} -> Integer.to_string(value) end)

  defp numbers({:error, reason}), do: Atom.to_string(reason)

  defp stat(socket, name) do
    {:ok, [{^name, value}]} = :inet.getstat(socket, [name])
    value
  end

  defp until(condition) do
    if condition.() do
      :ok
    else
      receive(after: (1 -> until(condition)))
    end
  end

  defp next(socket) do
    receive do
      {:tcp, ^socket, data} -> {:tcp, data}
      {:tcp_error, ^socket, reason} -> {:tcp_error, reason}
      {:tcp_closed, ^socket} -> {:tcp_closed, :none}
      {:tcp_passive, ^socket} -> {:tcp_passive, :none}
    after
      @timeout -> {:nothing, :none}
    end
  end

  defp next_datagram(socket) do
    receive do
      {:udp, ^socket, _ip, _port, data} -> {:udp, data}
      {:udp_passive, ^socket} -> {:udp_passive, :none}
    after
      @timeout -> {:nothing, :none}
    end
  end

  defp data({:ok, {_ip, _port, data}}), do: {:ok, data}
  defp data({:error, reason}), do: {:error, reason}

  defp await(down) do
    receive do
      {:DOWN, ^down, :process, _process, reason} -> :normal = reason
    end
  end

  defp set_packet(socket, 1), do: :inet.setopts(socket, packet: 1)
  defp set_packet(socket, 2), do: :inet.setopts(socket, packet: 2)
  defp set_packet(socket, 4), do: :inet.setopts(socket, packet: 4)

  defp open({_, _, _, _} = ip), do: :gen_udp.open(0, [:binary, active: false, ip: ip])
  defp open(ip), do: :gen_udp.open(0, [:inet6, :binary, active: false, ip: ip])

  defp pair do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    accepted(listener)
  end

  defp accepted(listener) do
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {client, accepted}
  end
end
