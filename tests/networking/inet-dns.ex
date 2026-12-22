defmodule NativeInetDns do
  @ipv4 {127, 0, 0, 1}
  @ipv6 {0, 0, 0, 0, 0, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    names4()
    names6()
    between_families()
    finished()
    reset()

    IO.puts("sockets of each kind")

    for kind <- [:tcp, :tcp6, :udp, :udp6] do
      socket = open(kind)
      IO.inspect({kind, named(:inet.sockname(socket)), named(:inet.peername(socket))})
    end

    IO.puts("listeners of either family")
    for family <- [:inet, :inet6], do: IO.inspect({family, served(family)})

    localhost()
    numeric()
    unknown_names()
    other_hosts()
    families()
    timeouts()
    together()
  end

  # Diagnosed for its argument.
  def not_a_socket, do: :inet.sockname(:socket)

  def bad_timeout, do: :inet.getaddr(~c"localhost", :inet, :soon)

  # Looking up hosts needs no socket code.
  def lookup_only, do: IO.inspect(:inet.getaddrs(~c"localhost", :inet))

  # An IPv4 socket has only addresses of four integers, and an IPv6 one only
  # those of eight. These accept no other.
  @spec octets({integer(), integer(), integer(), integer()}) :: String.t()
  defp octets({a, b, c, d}), do: Enum.join([a, b, c, d], ".")

  @spec groups(
          {integer(), integer(), integer(), integer(), integer(), integer(), integer(), integer()}
        ) ::
          String.t()
  defp groups({a, b, c, d, e, f, g, h}), do: Enum.join([a, b, c, d, e, f, g, h], ":")

  defp names4 do
    {:ok, any} = :gen_tcp.listen(0, [:binary, active: false])
    {:ok, {address, port}} = :inet.sockname(any)
    report("IPv4 wildcard listener", {octets(address), :inet.port(any) == {:ok, port}})
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv4])
    {:ok, {address, port}} = :inet.sockname(listener)
    report("IPv4 listener", {octets(address), :inet.port(listener) == {:ok, port}})
    report("its peer", :inet.peername(listener))
    {:ok, client} = :gen_tcp.connect(address, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {:ok, {near, near_port}} = :inet.sockname(client)
    {:ok, {far, far_port}} = :inet.peername(client)
    report("client", {octets(near), octets(far), far_port == port, near_port != port})
    report("accepted, own", :inet.sockname(accepted) == {:ok, {far, far_port}})
    report("accepted, peer", :inet.peername(accepted) == {:ok, {near, near_port}})
    :ok = :gen_tcp.close(listener)
    report("closed listener", {:inet.sockname(listener), :inet.peername(listener)})
    report("accepted, listener closed", :inet.sockname(accepted) == {:ok, {far, port}})
    :ok = :gen_tcp.close(client)
    report("closed client", {:inet.sockname(client), :inet.peername(client)})

    {:ok, socket} = :gen_udp.open(0, [:binary, active: false, ip: @ipv4])
    {:ok, {address, port}} = :inet.sockname(socket)
    report("IPv4 UDP", {octets(address), :inet.port(socket) == {:ok, port}})
    :ok = :gen_udp.send(socket, address, port, "x")
    {:ok, {^address, ^port, "x"}} = :gen_udp.recv(socket, 0, @timeout)
    report("its peer", :inet.peername(socket))
    :ok = :gen_udp.close(socket)
    report("closed UDP", {:inet.sockname(socket), :inet.peername(socket)})
  end

  defp names6 do
    {:ok, any} = :gen_tcp.listen(0, [:binary, :inet6, active: false])
    {:ok, {address, port}} = :inet.sockname(any)
    report("IPv6 wildcard listener", {groups(address), :inet.port(any) == {:ok, port}})
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv6])
    {:ok, {address, port}} = :inet.sockname(listener)
    report("IPv6 listener", {groups(address), :inet.port(listener) == {:ok, port}})
    report("its peer", :inet.peername(listener))
    {:ok, client} = :gen_tcp.connect(address, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {:ok, {near, near_port}} = :inet.sockname(client)
    {:ok, {far, far_port}} = :inet.peername(client)
    report("client", {groups(near), groups(far), far_port == port, near_port != port})
    report("accepted, own", :inet.sockname(accepted) == {:ok, {far, far_port}})
    report("accepted, peer", :inet.peername(accepted) == {:ok, {near, near_port}})
    :ok = :gen_tcp.close(listener)
    report("closed listener", {:inet.sockname(listener), :inet.peername(listener)})
    :ok = :gen_tcp.close(client)
    report("closed client", {:inet.sockname(client), :inet.peername(client)})

    {:ok, socket} = :gen_udp.open(0, [:binary, :inet6, active: false])
    {:ok, {address, port}} = :inet.sockname(socket)
    report("IPv6 UDP", {groups(address), :inet.port(socket) == {:ok, port}})
    report("its peer", :inet.peername(socket))
    :ok = :gen_udp.close(socket)
    report("closed UDP", {:inet.sockname(socket), :inet.peername(socket)})
  end

  # The same connection has addresses of four integers at one end and of eight
  # at the other.
  defp between_families do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, :inet6, active: false])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ipv4, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {:ok, {near, near_port}} = :inet.sockname(client)
    {:ok, {far, ^port}} = :inet.peername(client)
    report("IPv4 client", {octets(near), octets(far)})
    {:ok, {near, ^port}} = :inet.sockname(accepted)
    {:ok, {far, ^near_port}} = :inet.peername(accepted)
    report("on an IPv6 listener", {groups(near), groups(far)})
    # Any process can ask.
    owner = self()
    spawn(fn -> send(owner, {:name, :inet.peername(accepted) == {:ok, {far, near_port}}}) end)

    receive do
      {:name, same} -> report("from another process", same)
    after
      @timeout -> raise "no answer"
    end
  end

  # A socket that got the end of its peer's data gives up its own connection,
  # unless exit_on_close says otherwise.
  defp finished do
    {listener, client, accepted} = connected()
    :ok = :gen_tcp.shutdown(client, :write)
    report("shut for writing", names(client))
    report("end of data", :gen_tcp.recv(accepted, 0, @timeout))
    report("connection given up", names(accepted))
    report("still so", names(accepted))
    report("end of data for its peer", :gen_tcp.recv(client, 0, @timeout))
    report("both ends finished", names(client))
    :ok = :gen_tcp.close(accepted)
    report("closed", names(accepted))
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(listener)
  end

  # Closing a socket with unread data resets the connection.
  defp reset do
    {listener, client, accepted} = connected()
    :ok = :gen_tcp.send(client, "ab")
    {:ok, "a"} = :gen_tcp.recv(accepted, 1, @timeout)
    :ok = :gen_tcp.close(accepted)
    report("reset", :gen_tcp.recv(client, 0, @timeout))
    report("after a reset", names(client))
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(listener)
  end

  defp connected do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ipv4])
    {:ok, port} = :inet.port(listener)

    {:ok, client} =
      :gen_tcp.connect(@ipv4, port, [:binary, active: false, exit_on_close: false])

    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {listener, client, accepted}
  end

  defp names(socket), do: {named(:inet.sockname(socket)), named(:inet.peername(socket))}

  defp named({:ok, {address, port}}), do: {address, port > 0}
  defp named({:error, reason}), do: reason

  # The type of these sockets leaves both their protocol and their family open.
  defp open(:tcp), do: opened(:gen_tcp.listen(0, [:binary, active: false, ip: @ipv4]))
  defp open(:tcp6), do: opened(:gen_tcp.listen(0, [:binary, active: false, ip: @ipv6]))
  defp open(:udp), do: opened(:gen_udp.open(0, [:binary, active: false, ip: @ipv4]))
  defp open(:udp6), do: opened(:gen_udp.open(0, [:binary, active: false, ip: @ipv6]))

  defp opened({:ok, socket}), do: socket

  defp listen(:inet), do: :gen_tcp.listen(0, [:binary, active: false, ip: @ipv4])
  defp listen(:inet6), do: :gen_tcp.listen(0, [:binary, active: false, ip: @ipv6])

  # Every call takes a TCP socket whose family only the running program knows.
  defp served(family) do
    {:ok, listener} = listen(family)
    {:ok, port} = :inet.port(listener)
    {:ok, client} = dial(family, port)
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    :ok = :gen_tcp.send(client, ["pi", ?n, "g"])
    {:ok, data} = :gen_tcp.recv(accepted, 4, @timeout)
    :ok = :gen_tcp.shutdown(client, :write)
    ended = :gen_tcp.recv(accepted, 0, @timeout)
    ends = {named(:inet.peername(client)), names(listener)}
    :ok = :gen_tcp.close(accepted)
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(listener)
    {data, ended, ends, names(client)}
  end

  defp dial(:inet, port), do: :gen_tcp.connect(@ipv4, port, [:binary, active: false])
  defp dial(:inet6, port), do: :gen_tcp.connect(@ipv6, port, [:binary, active: false])

  defp localhost do
    {:ok, address} = :inet.getaddr(~c"localhost", :inet)
    report("localhost", octets(address))
    {:ok, address6} = :inet.getaddr(~c"localhost", :inet6)
    report("localhost, IPv6", groups(address6))
    report("all of them", {every(~c"localhost", :inet), every(~c"localhost", :inet6)})
    report("upper case", {:inet.getaddr(~c"LocalHost", :inet), every(~c"LOCALHOST", :inet6)})
    report("atom", {:inet.getaddr(:localhost, :inet), :inet.getaddr(:localhost, :inet6)})
    # The way of a client that knows only the name of its server.
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: address])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(address, port, [:binary, active: false])
    report("connected to it", :inet.peername(client) == {:ok, {address, port}})
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(listener)
  end

  # A hosts file may name an address twice.
  defp every(host, family) do
    {:ok, addresses} = :inet.getaddrs(host, family)
    Enum.uniq(addresses)
  end

  # OTP finds all of these without a name server. It takes one to four numbers
  # for an IPv4 address, and octal ones too.
  defp numeric do
    IO.puts("numeric hosts")

    for host <-
          ~w(127.0.0.1 0.0.0.0 255.255.255.255 0 1 4294967295 127.1 1.65536 1.16777215 1.2.3) ++
            ~w(1.2.65535 .1 1..2 .. 00 0000.1 0177.0.0.1 01.02.03.04 1.2.3.0377 037777777777) ++
            ~w(::1 :: ::ffff:127.0.0.1 ::1.2.3.4 2001:DB8::A 1:2:3:4:5:6:7:8 1:2:3:4:5:6:7::) ++
            ~w(::2:3:4:5:6:7:8 1:2:3:4:5:6:1.2.3.4 ::1%1 ::1%4294967296 ::1%lo ::1% fe80::1%7) ++
            ~w(fe80::1% fe80::1%1x fe80::1%nosuch fec0::1%lo) do
      IO.inspect({host, found(String.to_charlist(host))})
    end

    report("atoms", {found(:"127.0.0.1"), found(:"::1")})
    IO.puts("numbers out of range")

    # It would ask a name server for the IPv6 addresses of these.
    for host <-
          ~w(4294967296 1.16777216 1.2.65536 256.0.0.1 1.2.3.256 1.256.3.4 1.2.3.4.5 0400.1) ++
            ~w(08.0.0.1 1.2.3.0400 040000000000 99999999999999999999) do
      name = String.to_charlist(host)
      IO.inspect({host, :inet.getaddr(name, :inet), :inet.getaddrs(name, :inet)})
    end
  end

  # Both calls in both families.
  defp found(host) do
    {:inet.getaddr(host, :inet), :inet.getaddrs(host, :inet), :inet.getaddr(host, :inet6),
     :inet.getaddrs(host, :inet6)}
  end

  # No name server could know these, so OTP asks none.
  defp unknown_names do
    IO.puts("unknown names")
    IO.inspect({"", found(~c""), found([]), found(:"")})
    IO.inspect({"a..b", found(~c"a..b"), found(:"a..b")})
    IO.inspect({"long label", found(:lists.duplicate(64, ?a))})
    IO.inspect({"long name", found(:lists.duplicate(300, ?a))})
  end

  defp other_hosts do
    IO.puts("addresses")
    IO.inspect(found(@ipv4))
    IO.inspect(found(@ipv6))
    IO.inspect(found({0, 0, 0, 0, 0, 0xFFFF, 0x7F00, 1}))
    IO.inspect(found({255, 255, 255, 255}))
    IO.inspect(found({65_535, 0, 0, 0, 0, 0, 0, 65_535}))
    IO.inspect(found({1, 2, 3, 256}))
    IO.inspect(found({-1, 2, 3, 4}))
    IO.inspect(found({1, 2, 18_446_744_073_709_551_617, 4}))
    IO.inspect(found({0, 0, 0, 0, 0, 0, 0, 65_536}))
    IO.inspect(found({0, 0, 0, 0, 0, 0, 0, -1}))

    IO.puts("terms that are no hosts")
    IO.inspect(found("localhost"))
    IO.inspect(found(""))
    IO.inspect(found({1, 2, 3}))
    IO.inspect(found({1, 2, 3, :four}))
    IO.inspect(found({1.0, 2, 3, 4}))
    IO.inspect(found({:local, "/tmp/socket"}))
    IO.inspect(found(127))
    IO.inspect(found(%{host: "localhost"}))
    IO.inspect(found([~c"localhost"]))
    IO.inspect(found(["localhost"]))
    IO.inspect(found([:localhost]))
    IO.inspect(found([?a, :b]))
    IO.inspect(found([?1 | ?2]))
    IO.inspect(found([?1, ?2 | "3"]))
    IO.inspect(found(~c"local host"))
    IO.inspect(found(~c" 127.0.0.1"))
    IO.inspect(found(~c"127.0.0.1\n"))
    IO.inspect(found(~c"café"))
    IO.inspect(found(:"local host"))
    IO.inspect(found(:café))
    IO.inspect(found([0]))
    IO.inspect(found([127]))
    IO.inspect(found([-1]))
    IO.inspect(found([18_446_744_073_709_551_713]))

    IO.puts("hosts of each kind")

    for kind <- [:name, :atom, :ipv4, :ipv6, :string, :bad] do
      IO.inspect({kind, found(host(kind))})
    end

    for depth <- 0..2, do: IO.inspect({depth, found(nested(depth))})
  end

  # Hosts whose layout the caller learns only as it runs.
  defp host(:name), do: ~c"127.0.0.1"
  defp host(:atom), do: :"127.0.0.1"
  defp host(:ipv4), do: @ipv4
  defp host(:ipv6), do: @ipv6
  defp host(:string), do: "127.0.0.1"
  defp host(:bad), do: {1, 2, 3, 1000}

  # A list within a list is no name, whatever the type says of them both.
  defp nested(0), do: ~c"127.0.0.1"
  defp nested(depth), do: [nested(depth - 1)]

  # OTP checks the parts of an address before its family, and a name's
  # characters too.
  defp families do
    IO.puts("families")

    for family <- [:inet, :inet6, :local, nil] do
      IO.inspect(
        {family, :inet.getaddr(~c"localhost", family), :inet.getaddrs(~c"::1", family),
         :inet.getaddr(@ipv4, family), :inet.getaddrs(@ipv6, family),
         :inet.getaddr({1, 2, 3, 256}, family), :inet.getaddr(~c"a b", family)}
      )
    end

    IO.inspect({:inet.getaddr(~c"localhost", 4), :inet.getaddr(@ipv4, "inet")})
    IO.inspect({:inet.getaddrs(~c"localhost", :local), :inet.getaddrs(@ipv4, :local)})
  end

  # A timeout has no effect, but OTP starts a timer for it first.
  defp timeouts do
    IO.puts("timeouts")

    for timeout <- [
          0,
          1000,
          4_294_967_296,
          -1,
          18_446_744_073_709_551_615,
          -18_446_744_073_709_551_616
        ] do
      IO.inspect(
        {timeout, attempt(fn -> :inet.getaddr(~c"localhost", :inet, timeout) end),
         attempt(fn -> :inet.getaddrs(@ipv6, :inet6, timeout) end),
         attempt(fn -> :inet.getaddr({1, 2, 3, 256}, :inet, timeout) end)}
      )
    end

    report("infinity", :inet.getaddr(~c"localhost", :inet6, :infinity))
  end

  defp attempt(call) do
    call.()
  rescue
    error in ArgumentError -> {:raised, Exception.message(error)}
  end

  defp together do
    owner = self()

    for index <- 1..100 do
      spawn(fn -> send(owner, {:found, index, :inet.getaddr(~c"localhost", :inet)}) end)
    end

    found = for index <- 1..100, do: next_found(index)
    report("lookups at once", Enum.uniq(found))
  end

  defp next_found(index) do
    receive do
      {:found, ^index, result} -> result
    after
      @timeout -> :nothing
    end
  end

  defp report(label, result) do
    IO.puts(label)
    IO.inspect(result)
  end
end
