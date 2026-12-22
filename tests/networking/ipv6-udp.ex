defmodule NativeUdpIpv6 do
  @ipv4 {127, 0, 0, 1}
  @ipv6 {0, 0, 0, 0, 0, 0, 0, 1}
  # The IPv4 loopback address as an IPv6 socket gives it.
  @mapped {0, 0, 0, 0, 0, 0xFFFF, 0x7F00, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    exchange()
    waiting()
    between_families()

    IO.puts("sockets of each kind")

    for kind <- [:none, :inet, :inet6, :inet_first, :inet6_first, :any, :mapped] do
      {:ok, socket} = open(kind)
      IO.inspect({kind, reached(socket)})
      :ok = :gen_udp.close(socket)
    end

    payloads()
    sizes()
    refusals()

    IO.puts("address parts")
    # Cut to 16 bits, all but the first would be 0 or 1.
    for part <- [65_535, 65_536, 65_537, -65_535, 18_446_744_073_709_551_617] do
      IO.inspect({part, open_on(part), send_to(part)})
    end

    share_port()

    IO.puts("sockets that share an address")

    for family <- [:inet, :inet6], first <- [false, true], second <- [false, true] do
      IO.inspect({family, first, second, shared(family, first, second)})
    end

    report("last reuseaddr applies", {repeated(false), repeated(true)})
    closed()
  end

  # The diagnostics for these describe the family of the options or socket.
  def not_boolean, do: :gen_udp.open(0, [:binary, :inet6, active: false, reuseaddr: :yes])

  def host_name do
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false])
    :gen_udp.send(socket, ~c"localhost", 1, "x")
  end

  def host_name_from_ipv6 do
    {:ok, socket} = :gen_udp.open(0, [:binary, :inet6, active: false])
    :gen_udp.send(socket, ~c"localhost", 1, "x")
  end

  defp exchange do
    {:ok, sender} = :gen_udp.open(0, [:binary, :inet6, active: false, ip: @ipv6])
    {:ok, receiver} = :gen_udp.open(0, [:binary, active: false, ip: @ipv6])
    true = :erlang.is_port(sender)
    {:ok, sender_port} = :inet.port(sender)
    {:ok, port} = :inet.port(receiver)
    report("ports", port > 0 and port <= 65_535 and port != sender_port)
    report_error("duplicate bind", :gen_udp.open(port, [:binary, active: false, ip: @ipv6]))
    report("nothing yet, zero timeout", :gen_udp.recv(receiver, 0, 0))
    report("nothing yet, finite timeout", :gen_udp.recv(receiver, 0, 25))
    report("send", :gen_udp.send(sender, @ipv6, port, <<0, 255, 10>>))
    {:ok, {address, reply_port, data}} = :gen_udp.recv(receiver, 1, @timeout)
    report("recv", {address, reply_port == sender_port, data})
    report("groups", groups(address))
    report("reply to the sender", :gen_udp.send(receiver, address, reply_port, ["re", ?:, data]))
    {:ok, {@ipv6, ^port, reply}} = :gen_udp.recv(sender, 0, :infinity)
    report("reply", reply)
    report("send nothing", :gen_udp.send(sender, @ipv6, port, ""))
    {:ok, {{0, 0, 0, 0, 0, 0, 0, last}, _port, empty}} = :gen_udp.recv(receiver, 0)
    report("empty packet", {last, empty})
    report("negative length", :gen_udp.recv(receiver, -1, 0))
    report("negative timeout", :gen_udp.recv(receiver, 0, -1))
    :ok = :gen_udp.close(sender)
    :ok = :gen_udp.close(receiver)
  end

  # Only peers of an IPv6 socket have eight groups, and only those of an IPv4
  # socket have four octets.
  @spec groups(
          {integer(), integer(), integer(), integer(), integer(), integer(), integer(), integer()}
        ) ::
          String.t()
  defp groups({a, b, c, d, e, f, g, h}), do: Enum.join([a, b, c, d, e, f, g, h], ":")

  @spec octets({integer(), integer(), integer(), integer()}) :: String.t()
  defp octets({a, b, c, d}), do: Enum.join([a, b, c, d], ".")

  defp waiting do
    {:ok, socket} = :gen_udp.open(0, [:binary, :inet6, active: false])
    {:ok, port} = :inet.port(socket)
    owner = self()

    spawn(fn ->
      send(owner, :waiting)
      {:ok, {address, _port, data}} = :gen_udp.recv(socket, 0, @timeout)
      send(owner, {:packet, address, data})
    end)

    receive do
      :waiting -> :ok
    after
      @timeout -> raise "the receiver did not start"
    end

    :ok = :gen_udp.send(socket, @ipv6, port, "wake")

    receive do
      {:packet, address, data} -> report("packet for a waiting process", {address, data})
    after
      @timeout -> raise "the packet did not wake its receiver"
    end

    :ok = :gen_udp.close(socket)
  end

  defp between_families do
    {:ok, any} = :gen_udp.open(0, [:binary, :inet6, active: false])
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false, ip: @ipv4])
    {:ok, any_port} = :inet.port(any)
    {:ok, port} = :inet.port(socket)
    report("IPv4 to the IPv6 wildcard", :gen_udp.send(socket, @ipv4, any_port, "four"))
    {:ok, {address, ^port, "four"}} = :gen_udp.recv(any, 0, @timeout)
    report("its sender", address)
    report("reply", :gen_udp.send(any, address, port, ["six"]))
    {:ok, {address, ^any_port, "six"}} = :gen_udp.recv(socket, 0, @timeout)
    report("its sender", octets(address))
    report("IPv4 address from IPv6", :gen_udp.send(any, address, port, "x"))
    report("mapped address from IPv4", :gen_udp.send(socket, @mapped, any_port, "x"))
    report("neither arrived", {:gen_udp.recv(any, 0, 0), :gen_udp.recv(socket, 0, 0)})
    :ok = :gen_udp.close(any)
    :ok = :gen_udp.close(socket)
  end

  # The first family that the options name applies. Without one, the address
  # decides. The type of these sockets leaves their family open.
  defp open(:none), do: :gen_udp.open(0, [:binary, active: false])
  defp open(:inet), do: :gen_udp.open(0, [:binary, :inet, active: false, ip: @ipv4])
  defp open(:inet6), do: :gen_udp.open(0, [:binary, :inet6, active: false])
  defp open(:inet_first), do: :gen_udp.open(0, [:inet, :binary, :inet6, active: false])
  defp open(:inet6_first), do: :gen_udp.open(0, [:inet6, :binary, :inet, active: false])

  defp open(:any),
    do: :gen_udp.open(0, [:binary, active: false, ip: {0, 0, 0, 0, 0, 0, 0, 0}])

  defp open(:mapped), do: :gen_udp.open(0, [:binary, active: false, ip: @mapped])

  # Which addresses of its own a socket sends to, and what it reports as the
  # sender.
  defp reached(socket) when is_port(socket) do
    {:ok, port} = :inet.port(socket)
    {sent(socket, @ipv4, port), sent(socket, @ipv6, port), sent(socket, @mapped, port)}
  end

  defp sent(socket, address, port),
    do: sender(:gen_udp.send(socket, address, port, "x"), socket, port)

  defp sender({:error, reason}, _socket, _port), do: Atom.to_string(reason)

  defp sender(:ok, socket, port) do
    {:ok, {sender, ^port, "x"}} = :gen_udp.recv(socket, 0, @timeout)
    :ok = :gen_udp.send(socket, sender, port, ["y"])
    {:ok, {^sender, ^port, "y"}} = :gen_udp.recv(socket, 0, @timeout)
    shown(sender)
  end

  defp shown({_, _, _, _} = address), do: octets(address)
  defp shown({_, _, _, _, _, _, _, _} = address), do: groups(address)

  defp payloads do
    {:ok, four} = :gen_udp.open(0, [:binary, active: false, ip: @ipv4])
    {:ok, six} = :gen_udp.open(0, [:binary, active: false, ip: @ipv6])
    exchange_payload("binaries", four, six, ["ab", "", "c"])
    exchange_payload("bytes", four, six, [0, 10, 255])
    exchange_payload("nested improper", four, six, [?a, [?b, [] | "c"], ~c"d" | <<0, 255>>])
    exchange_payload("empty list", four, six, [[], ""])
    # The packet is itself an element of the list the driver gets.
    exchange_payload("bare byte", four, six, ?A)
    exchange_payload("bare integer", four, six, 256)
    exchange_payload("large byte", four, six, ["ab", 256])
    exchange_payload("negative byte", four, six, [?a, [-1]])
    exchange_payload("integer tail", four, six, [1 | 255])
    exchange_payload("atom", four, six, :bad)
    exchange_payload("atom element", four, six, ["ab", :bad])
    exchange_payload("tuple", four, six, {"b"})
    exchange_payload("bits", four, six, [<<1::1>>])

    for kind <- [:binary, :list, :byte, :atom] do
      exchange_payload(kind, four, six, selected(kind))
    end

    :ok = :gen_udp.close(four)
    :ok = :gen_udp.close(six)
  end

  # Payloads whose layout the caller learns only as it runs.
  defp selected(:binary), do: "flat"
  defp selected(:list), do: ["li", [?s, "t"]]
  defp selected(:byte), do: ?b
  defp selected(:atom), do: :bad

  defp exchange_payload(label, four, six, payload) do
    IO.inspect({label, echoed(four, @ipv4, payload), echoed(six, @ipv6, payload)})
  end

  # What a socket gets from itself for a payload. For a refused one it is the
  # marker sent next, which shows that no part of the payload was sent.
  defp echoed(socket, address, payload) do
    {:ok, port} = :inet.port(socket)
    result = :gen_udp.send(socket, address, port, payload)
    :ok = mark(result, socket, address, port)
    {:ok, {^address, ^port, data}} = :gen_udp.recv(socket, 0, @timeout)
    {result, data}
  end

  defp mark(:ok, _socket, _address, _port), do: :ok

  defp mark({:error, _reason}, socket, address, port),
    do: :gen_udp.send(socket, address, port, "|")

  # An IPv6 packet can be 20 bytes longer, and a receiver keeps 9 KiB.
  defp sizes do
    {:ok, four} = :gen_udp.open(0, [:binary, active: false, ip: @ipv4])
    {:ok, six} = :gen_udp.open(0, [:binary, active: false, ip: @ipv6])

    for size <- [9_217, 65_507, 65_508, 65_527, 65_528, 65_536] do
      payload = :binary.copy("x", size)
      {result4, data4} = echoed(four, @ipv4, payload)
      {result6, data6} = echoed(six, @ipv6, [payload])
      IO.inspect({size, {result4, byte_size(data4)}, {result6, byte_size(data6)}})
    end

    :ok = :gen_udp.close(four)
    :ok = :gen_udp.close(six)
  end

  defp refusals do
    IO.puts("open on an address of the other family")
    refused(fn -> :gen_udp.open(0, [:binary, :inet6, active: false, ip: @ipv4]) end)
    refused(fn -> :gen_udp.open(0, [:binary, :inet, active: false, ip: @ipv6]) end)
    refused(fn -> :gen_udp.open(0, [:inet6, :binary, :inet, active: false, ip: @ipv4]) end)
    IO.puts("open on a port out of range")
    refused(fn -> :gen_udp.open(65_536, [:binary, :inet6, active: false]) end)
    refused(fn -> :gen_udp.open(-2, [:binary, active: false, ip: @ipv6]) end)
    refused(fn -> :gen_udp.open(-65_536, [:binary, active: false, ip: @ipv6]) end)
    # OTP lets this one stand for no port at all.
    {:ok, chosen} = :gen_udp.open(-1, [:binary, :inet6, active: false])
    {:ok, port} = :inet.port(chosen)
    report("open on port -1", port > 0 and port < 65_536)
    IO.puts("open on a link-local address without its scope")
    link = {0xFE80, 0, 0, 0, 0, 0, 0, 1}
    refused(fn -> :gen_udp.open(0, [:binary, active: false, ip: link]) end)

    # OTP checks the parts of the address, its family, the port and the
    # payload in turn.
    IO.puts("send with several bad arguments")
    {:ok, four} = :gen_udp.open(0, [:binary, active: false])
    refused(fn -> :gen_udp.send(chosen, {0, 0, 0, 256}, -1, :bad) end)
    refused(fn -> :gen_udp.send(chosen, {0, 0, 0, 0, 0, 0, 0, -1}, -1, :bad) end)
    refused(fn -> :gen_udp.send(chosen, @ipv4, -1, :bad) end)
    refused(fn -> :gen_udp.send(chosen, @ipv6, -1, :bad) end)
    refused(fn -> :gen_udp.send(chosen, @ipv6, 65_536, "x") end)
    refused(fn -> :gen_udp.send(chosen, @ipv6, 0, :bad) end)
    refused(fn -> :gen_udp.send(chosen, @ipv6, 0, "x") end)
    refused(fn -> :gen_udp.send(four, {65_536, 0, 0, 0, 0, 0, 0, 1}, -1, :bad) end)
    refused(fn -> :gen_udp.send(four, @ipv6, -1, :bad) end)
    refused(fn -> :gen_udp.send(four, @ipv4, 0, "x") end)
    :ok = :gen_udp.close(chosen)
    :ok = :gen_udp.close(four)
  end

  # A valid address here is one for documentation, which no system has.
  defp open_on(part) do
    refusal(fn ->
      :gen_udp.open(0, [:binary, active: false, ip: {0x2001, 0xDB8, 0, 0, 0, 0, 0, part}])
    end)
  end

  # Nothing is refused for a valid address here except its port.
  defp send_to(part) do
    {:ok, socket} = :gen_udp.open(0, [:binary, :inet6, active: false])
    result = refusal(fn -> :gen_udp.send(socket, {0, 0, 0, 0, 0, 0, 0, part}, 0, "x") end)
    :ok = :gen_udp.close(socket)
    result
  end

  defp refused(call), do: IO.inspect(refusal(call))

  defp refusal(call) do
    {:error, reason} = call.()
    {:error, reason}
  rescue
    error in FunctionClauseError -> {:raised, Exception.message(error)}
  catch
    :exit, reason -> {:exit, reason}
  end

  # A socket on the IPv6 wildcard also holds its port for IPv4, and one on the
  # loopback address does not. The wildcard's port was free in both families.
  defp share_port do
    {:ok, any} = :gen_udp.open(0, [:binary, :inet6, active: false])
    {:ok, port} = :inet.port(any)
    neighbor = :gen_udp.open(port, [:binary, active: false, ip: @ipv4])
    report_error("IPv4 beside the IPv6 wildcard", neighbor)
    :ok = :gen_udp.close(any)
    {:ok, six} = :gen_udp.open(port, [:binary, active: false, ip: @ipv6])
    {:ok, four} = :gen_udp.open(port, [:binary, active: false, ip: @ipv4])
    report("IPv4 beside the IPv6 loopback", :inet.port(four) == {:ok, port})
    :ok = :gen_udp.close(four)
    :ok = :gen_udp.close(six)
  end

  # Whether a second socket can open the address of the first. If so, the
  # system chooses the one of them that gets a packet.
  defp shared(family, first, second) do
    {:ok, socket} = reusable(family, 0, first)
    {:ok, port} = :inet.port(socket)
    result = share(reusable(family, port, second), socket, loopback(family), port)
    :ok = :gen_udp.close(socket)
    result
  end

  defp share({:error, reason}, _socket, _address, _port), do: {:error, reason}

  defp share({:ok, other}, socket, address, port) do
    owner = self()

    for receiver <- [socket, other] do
      spawn(fn -> send(owner, {:received, received(:gen_udp.recv(receiver, 0, @timeout))}) end)
    end

    :ok = :gen_udp.send(other, address, port, "x")
    first = next_received()
    # This ends the wait of the socket that got nothing.
    :ok = :gen_udp.close(socket)
    :ok = :gen_udp.close(other)
    {first, next_received()}
  end

  defp received({:ok, {_address, _port, "x"}}), do: :packet
  defp received({:error, reason}), do: reason

  defp next_received do
    receive do
      {:received, result} -> result
    after
      @timeout -> :nothing
    end
  end

  defp loopback(:inet), do: @ipv4
  defp loopback(:inet6), do: @ipv6

  defp reusable(:inet, port, true),
    do: :gen_udp.open(port, [:binary, active: false, ip: @ipv4, reuseaddr: true])

  defp reusable(:inet, port, false),
    do: :gen_udp.open(port, [:binary, active: false, ip: @ipv4, reuseaddr: false])

  defp reusable(:inet6, port, true),
    do: :gen_udp.open(port, [:binary, active: false, ip: @ipv6, reuseaddr: true])

  defp reusable(:inet6, port, false),
    do: :gen_udp.open(port, [:binary, active: false, ip: @ipv6, reuseaddr: false])

  # The last of repeated options applies.
  defp repeated(true) do
    reopened(:gen_udp.open(0, [:binary, active: false, reuseaddr: false, reuseaddr: true]))
  end

  defp repeated(false) do
    reopened(:gen_udp.open(0, [:binary, active: false, reuseaddr: true, reuseaddr: false]))
  end

  defp reopened({:ok, socket}) do
    {:ok, port} = :inet.port(socket)
    result = opened(:gen_udp.open(port, [:binary, active: false, reuseaddr: true]))
    :ok = :gen_udp.close(socket)
    result
  end

  defp opened({:ok, socket}), do: :gen_udp.close(socket)
  defp opened({:error, reason}), do: {:error, reason}

  defp closed do
    {:ok, socket} = :gen_udp.open(0, [:binary, :inet6, active: false])
    report("close", :gen_udp.close(socket))
    report("close again", :gen_udp.close(socket))
    report("port after close", :inet.port(socket))
    report("recv after close", :gen_udp.recv(socket, 0, 0))
    IO.puts("send after close")
    refused(fn -> :gen_udp.send(socket, @ipv6, 1, "x") end)
    refused(fn -> :gen_udp.send(socket, @ipv6, -1, [:bad]) end)
    refused(fn -> :gen_udp.send(socket, @ipv4, 1, "x") end)
    refused(fn -> :gen_udp.send(socket, {0, 0, 0, 0, 0, 0, 0, 65_536}, 1, "x") end)
  end

  defp report(label, result) do
    IO.puts(label)
    IO.inspect(result)
  end

  defp report_error(label, {:error, reason}), do: report(label, {:error, reason})
end
