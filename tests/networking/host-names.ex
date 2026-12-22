# Clients that name their server instead of giving its address. No host here
# needs a name server: OTP finds each in the hosts file or in its own text.
defmodule NativeHostNames do
  @ipv4 {127, 0, 0, 1}
  @ipv6 {0, 0, 0, 0, 0, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    connections()
    connection_kinds()
    refused_connections()
    search_order()
    packets()
    packet_kinds()
    refused_packets()
    packet_order()
    together()
  end

  # Diagnosed for the host. Without an option for the family, an address of
  # eight integers would decide that of the socket, but a name would not.
  def undecided_family(name?) do
    :gen_tcp.connect(if(name?, do: ~c"localhost", else: @ipv6), 1, [:binary, active: false])
  end

  def undecided_family, do: undecided_family(true)

  defp connections do
    IO.puts("connect")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv4])
    {:ok, port} = :inet.port(listener)
    # A name does not choose the family, so its socket is an IPv4 one.
    {:ok, client} = :gen_tcp.connect(~c"localhost", port, [:binary, active: false])
    IO.puts(octets(exchange(listener, client)))
    {:ok, client} = :gen_tcp.connect(:localhost, port, [:binary, active: false], @timeout)
    IO.puts(octets(exchange(listener, client)))
    {:ok, client} = :gen_tcp.connect(~c"LocalHost", port, [:binary, :inet, active: false])
    IO.puts(octets(exchange(listener, client)))
    # OTP takes the first family.
    several = :gen_tcp.connect(~c"localhost", port, [:inet, :binary, :inet6, active: false])
    {:ok, client} = several
    IO.puts(octets(exchange(listener, client)))

    for host <- ~w(127.0.0.1 127.1 0177.0.0.1 2130706433) do
      name = String.to_charlist(host)
      {:ok, client} = :gen_tcp.connect(name, port, [:binary, active: false], :infinity)
      IO.inspect({host, exchange(listener, client)})
    end

    {:ok, client} = :gen_tcp.connect(:"127.0.0.1", port, [:binary, active: false], @timeout)
    IO.inspect(exchange(listener, client))
    :ok = :gen_tcp.close(listener)

    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv6])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(~c"localhost", port, [:binary, :inet6, active: false])
    IO.puts(groups(exchange(listener, client)))
    {:ok, client} = :gen_tcp.connect(:localhost, port, [:binary, :inet6, active: false], @timeout)
    IO.puts(groups(exchange(listener, client)))

    for host <- ~w(::1 0:0:0:0:0:0:0:1 ::0001) do
      name = String.to_charlist(host)
      {:ok, client} = :gen_tcp.connect(name, port, [:binary, :inet6, active: false], @timeout)
      IO.inspect({host, exchange(listener, client)})
    end

    {:ok, client} = :gen_tcp.connect(:"::1", port, [:binary, :inet6, active: false])
    IO.inspect(exchange(listener, client))
    :ok = :gen_tcp.close(listener)
  end

  # The address that the client reached, once data went both ways.
  defp exchange(listener, client) do
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    :ok = :gen_tcp.send(client, "ping")
    {:ok, "ping"} = :gen_tcp.recv(accepted, 4, @timeout)
    :ok = :gen_tcp.send(accepted, "pong")
    {:ok, "pong"} = :gen_tcp.recv(client, 4, @timeout)
    {:ok, {address, _port}} = :inet.peername(client)
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(accepted)
    address
  end

  @spec octets({integer(), integer(), integer(), integer()}) :: String.t()
  defp octets({a, b, c, d}), do: Enum.join([a, b, c, d], ".")

  @spec groups(
          {integer(), integer(), integer(), integer(), integer(), integer(), integer(), integer()}
        ) ::
          String.t()
  defp groups({a, b, c, d, e, f, g, h}), do: Enum.join([a, b, c, d, e, f, g, h], ":")

  # Hosts whose layout the caller learns only as it runs.
  defp host(:name), do: ~c"localhost"
  defp host(:atom), do: :localhost
  defp host(:ipv4), do: @ipv4
  defp host(:ipv6), do: @ipv6
  defp host(:text4), do: ~c"127.0.0.1"
  defp host(:text6), do: ~c"::1"
  defp host(:bad), do: {127, 0, 0, 256}
  defp host(:unknown), do: :"a..b"

  defp host4(:name), do: ~c"localhost"
  defp host4(:ipv4), do: @ipv4

  defp connection_kinds do
    IO.puts("hosts of each kind")
    kinds = [:name, :atom, :ipv4, :ipv6, :text4, :text6, :bad, :unknown]
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv4])
    {:ok, port} = :inet.port(listener)

    for kind <- [:name, :ipv4] do
      {:ok, client} = :gen_tcp.connect(host4(kind), port, [:binary, active: false], @timeout)
      IO.puts(octets(exchange(listener, client)))
    end

    for kind <- kinds do
      result =
        reached(listener, fn ->
          :gen_tcp.connect(host(kind), port, [:binary, :inet, active: false], @timeout)
        end)

      IO.inspect({kind, result})
    end

    :ok = :gen_tcp.close(listener)
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv6])
    {:ok, port} = :inet.port(listener)

    for kind <- kinds do
      result =
        reached(listener, fn ->
          :gen_tcp.connect(host(kind), port, [:binary, :inet6, active: false], @timeout)
        end)

      IO.inspect({kind, result})
    end

    :ok = :gen_tcp.close(listener)
  end

  defp reached(listener, connect) do
    result(listener, connect.())
  catch
    :exit, reason -> {:exit, reason}
  end

  defp result(listener, {:ok, client}), do: {:ok, exchange(listener, client)}
  defp result(_listener, {:error, reason}), do: {:error, reason}

  defp refused(call), do: IO.inspect(refusal(call))

  defp refusal(call) do
    {:error, reason} = call.()
    {:error, reason}
  rescue
    ArgumentError -> :raised
  catch
    :exit, reason -> {:exit, reason}
  end

  defp refused_connections do
    IO.puts("no server")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv4])
    {:ok, port} = :inet.port(listener)
    :ok = :gen_tcp.close(listener)
    refused(fn -> :gen_tcp.connect(~c"localhost", port, [:binary, active: false], @timeout) end)
    refused(fn -> :gen_tcp.connect(:localhost, port, [:binary, active: false]) end)
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv6])
    {:ok, port} = :inet.port(listener)
    :ok = :gen_tcp.close(listener)
    refused(fn -> :gen_tcp.connect(~c"localhost", port, [:binary, :inet6, active: false]) end)

    IO.puts("no address of the family")

    for name <- [~c"", ~c"a..b", :lists.duplicate(64, ?a), ~c"::1", ~c"1.2.3.256"] do
      refused(fn -> :gen_tcp.connect(name, 1, [:binary, active: false], @timeout) end)
      refused(fn -> :gen_tcp.connect(name, 1, [:binary, :inet, active: false]) end)
    end

    for name <- [~c"", ~c"a..b", ~c"127.0.0.1", ~c"::1%lo", ~c"1::2::3"] do
      refused(fn -> :gen_tcp.connect(name, 1, [:binary, :inet6, active: false]) end)
    end

    refused(fn -> :gen_tcp.connect(:"", 1, [:binary, active: false]) end)
    refused(fn -> :gen_tcp.connect([], 1, [:binary, active: false]) end)
    refused(fn -> :gen_tcp.connect(:"127.0.0.1", 1, [:binary, :inet6, active: false]) end)

    IO.puts("terms that are no hosts")
    refused(fn -> :gen_tcp.connect(~c"local host", 1, [:binary, active: false]) end)
    refused(fn -> :gen_tcp.connect(~c"127.0.0.1\n", 1, [:binary, active: false]) end)
    refused(fn -> :gen_tcp.connect(~c"café", 1, [:binary, :inet6, active: false]) end)
    refused(fn -> :gen_tcp.connect(:"local host", 1, [:binary, active: false]) end)
    refused(fn -> :gen_tcp.connect([300], 1, [:binary, active: false], @timeout) end)
    refused(fn -> :gen_tcp.connect([~c"localhost"], 1, [:binary, active: false]) end)
    refused(fn -> :gen_tcp.connect(["localhost"], 1, [:binary, active: false]) end)
    refused(fn -> :gen_tcp.connect([?a | ?b], 1, [:binary, active: false]) end)
    refused(fn -> :gen_tcp.connect([:localhost], 1, [:binary, active: false]) end)

    # The system finds it invalid, and connect exits for that.
    IO.puts("link-local address without its scope")
    refused(fn -> :gen_tcp.connect(~c"fe80::1", 1, [:binary, :inet6, active: false]) end)
  end

  # OTP checks the timeout, looks the host up and then checks the port.
  defp search_order do
    IO.puts("connect with several bad arguments")
    refused(fn -> :gen_tcp.connect(~c"a b", -1, [:binary, active: false], -1) end)
    refused(fn -> :gen_tcp.connect(~c"localhost", 1, [:binary, active: false], -1) end)
    refused(fn -> :gen_tcp.connect(~c"a b", -1, [:binary, active: false], 0) end)
    refused(fn -> :gen_tcp.connect(~c"a..b", -1, [:binary, active: false], 0) end)
    refused(fn -> :gen_tcp.connect(~c"a..b", 65_536, [:binary, :inet6, active: false]) end)
  end

  defp udp(ip) do
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false, ip: ip])
    {:ok, port} = :inet.port(socket)
    {socket, port}
  end

  defp packets do
    IO.puts("send")
    {socket, port} = udp(@ipv4)

    for host <- [~c"localhost", ~c"LOCALHOST", ~c"127.0.0.1", ~c"127.1", ~c"0177.0.0.1"] do
      :ok = :gen_udp.send(socket, host, port, "x")
      {:ok, {address, ^port, "x"}} = :gen_udp.recv(socket, 0, @timeout)
      IO.puts(octets(address))
    end

    :ok = :gen_udp.send(socket, :localhost, port, ["at", ?o, "m"])
    {:ok, {@ipv4, ^port, data}} = :gen_udp.recv(socket, 0, @timeout)
    IO.inspect(data)

    # The socket decides the family of the address.
    {socket, port} = udp(@ipv6)

    for host <- [~c"localhost", ~c"::1", ~c"0::0:1"] do
      :ok = :gen_udp.send(socket, host, port, "y")
      {:ok, {address, ^port, "y"}} = :gen_udp.recv(socket, 0, @timeout)
      IO.puts(groups(address))
    end

    :ok = :gen_udp.send(socket, :"::1", port, "atom")
    {:ok, {@ipv6, ^port, data}} = :gen_udp.recv(socket, 0, @timeout)
    IO.inspect(data)
  end

  defp packet_kinds do
    IO.puts("packets to hosts of each kind")

    for family <- [:inet, :inet6] do
      {socket, port} = either_udp(family)

      for kind <- [:name, :atom, :ipv4, :ipv6, :text4, :text6, :bad, :unknown] do
        IO.inspect({family, kind, arrival(socket, host(kind), port)})
      end

      :ok = :gen_udp.close(socket)
      IO.inspect({family, :closed, arrival(socket, host(:name), port)})
    end
  end

  # The type of this socket leaves its family open.
  defp either_udp(:inet), do: udp(@ipv4)
  defp either_udp(:inet6), do: udp(@ipv6)

  defp arrival(socket, host, port) do
    arrived(:gen_udp.send(socket, host, port, "z"), socket, port)
  catch
    :exit, reason -> {:exit, reason}
  end

  defp arrived({:error, reason}, _socket, _port), do: {:error, reason}

  defp arrived(:ok, socket, port) do
    {:ok, {address, ^port, data}} = :gen_udp.recv(socket, 0, @timeout)
    {address, data}
  end

  defp refused_packets do
    IO.puts("packets that go nowhere")
    {four, _port} = udp(@ipv4)
    {six, _port} = udp(@ipv6)

    for name <- [~c"", ~c"a..b", :lists.duplicate(300, ?a), ~c"::1", ~c"1.2.3.256"] do
      refused(fn -> :gen_udp.send(four, name, 9, "x") end)
    end

    for name <- [~c"", ~c"a..b", ~c"127.0.0.1", ~c"::1%lo"] do
      refused(fn -> :gen_udp.send(six, name, 9, "x") end)
    end

    IO.puts("terms that are no hosts")
    refused(fn -> :gen_udp.send(four, ~c"local host", 9, "x") end)
    refused(fn -> :gen_udp.send(six, :café, 9, "x") end)
    refused(fn -> :gen_udp.send(four, [256], 9, "x") end)
    refused(fn -> :gen_udp.send(four, ["localhost"], 9, "x") end)
    refused(fn -> :gen_udp.send(six, [~c"localhost"], 9, "x") end)
    refused(fn -> :gen_udp.send(four, [?a | ?b], 9, "x") end)
  end

  # OTP looks for the socket and the host, and then checks the port and the
  # payload.
  defp packet_order do
    IO.puts("send with several bad arguments")
    {four, port} = udp(@ipv4)
    {six, _port} = udp(@ipv6)
    refused(fn -> :gen_udp.send(four, ~c"localhost", port, [256]) end)
    refused(fn -> :gen_udp.send(four, ~c"a..b", -1, [256]) end)
    refused(fn -> :gen_udp.send(four, ~c"a b", -1, [256]) end)
    IO.inspect(raised(fn -> :gen_udp.send(four, ~c"localhost", 65_536, [256]) end))
    IO.inspect(raised(fn -> :gen_udp.send(six, :localhost, -1, "x") end))
    :ok = :gen_udp.close(four)
    refused(fn -> :gen_udp.send(four, ~c"a b", -1, [256]) end)
    refused(fn -> :gen_udp.send(four, ~c"localhost", 65_536, "x") end)
  end

  defp raised(call) do
    call.()
  rescue
    error in FunctionClauseError -> Exception.message(error)
  end

  # No more than the listener lets wait, so that the system refuses none.
  defp together do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv4])
    {:ok, port} = :inet.port(listener)
    owner = self()

    for index <- 1..5 do
      spawn(fn ->
        {:ok, client} = :gen_tcp.connect(~c"localhost", port, [:binary, active: false], @timeout)
        :ok = :gen_tcp.send(client, <<index>>)
        {:ok, reply} = :gen_tcp.recv(client, 1, @timeout)
        send(owner, {:reply, index, reply == <<index>>})
      end)
    end

    for _ <- 1..5 do
      {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
      {:ok, data} = :gen_tcp.recv(accepted, 1, @timeout)
      :ok = :gen_tcp.send(accepted, data)
      :ok = :gen_tcp.close(accepted)
    end

    replies = for index <- 1..5, do: next_reply(index)
    IO.puts("clients at once")
    IO.inspect(Enum.uniq(replies))
  end

  defp next_reply(index) do
    receive do
      {:reply, ^index, same} -> same
    after
      @timeout -> :nothing
    end
  end
end
