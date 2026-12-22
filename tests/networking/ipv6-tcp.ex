defmodule NativeTcpIpv6 do
  @ipv4 {127, 0, 0, 1}
  @ipv6 {0, 0, 0, 0, 0, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    exchange()

    IO.puts("clients that reach a listener, over IPv4 and IPv6")

    for options <- [:none, :inet, :inet6, :inet_first, :inet6_first, :loopback, :any, :mapped] do
      {:ok, listener} = listen(options)
      IO.inspect({options, reached(listener)})
      :ok = :gen_tcp.close(listener)
    end

    share_port()
    refusals()

    IO.puts("address parts")
    # Cut to 16 bits, all but the first would be 0 or 1.
    for part <- [65_535, 65_536, 65_537, -65_535, 18_446_744_073_709_551_617] do
      IO.inspect({part, listen_on(part), connect_to(part, @timeout), connect_to(part, 0)})
    end

    IO.puts("restarts")

    for first <- [false, true], second <- [false, true] do
      IO.inspect({first, second, restart(first, second)})
    end
  end

  # The diagnostics for these describe the family that the options name.
  def not_boolean, do: :gen_tcp.listen(0, [:binary, :inet6, active: false, reuseaddr: :yes])
  def host_name, do: :gen_tcp.connect(~c"localhost", 1, [:binary, :inet6, active: false])
  def host_name_without_family, do: :gen_tcp.connect(~c"localhost", 1, [:binary, active: false])

  defp exchange do
    {:ok, listener} =
      :gen_tcp.listen(0, [:binary, :inet6, active: false, packet: :raw, ip: @ipv6])

    {:ok, port} = :inet.port(listener)
    report_error("duplicate bind", :gen_tcp.listen(port, [:binary, active: false, ip: @ipv6]))
    {:ok, client} = :gen_tcp.connect(@ipv6, port, [:binary, :inet6, active: false, packet: :raw])
    {:ok, server} = :gen_tcp.accept(listener, @timeout)
    report("accepted port", :inet.port(server) == {:ok, port})
    {:ok, client_port} = :inet.port(client)
    report("client port", client_port > 0 and client_port <= 65_535 and client_port != port)
    report("send binary", :gen_tcp.send(client, <<"GET /", 0, 255>>))
    report("recv binary", :gen_tcp.recv(server, 7, @timeout))
    reply = ["HTTP/1.1 ", [~c"200", ?\s | "OK"], [[], [13, 10]], <<0, 255>> | "!"]
    report("send iodata", :gen_tcp.send(server, reply))
    report("recv iodata", :gen_tcp.recv(client, 20, @timeout))
    report("shutdown write", :gen_tcp.shutdown(client, :write))
    report("recv after shutdown", :gen_tcp.recv(server, 0, @timeout))
    :ok = :gen_tcp.close(server)
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(listener)
    refused = :gen_tcp.connect(@ipv6, port, [:binary, :inet6, active: false], @timeout)
    report_error("connect refused", refused)
  end

  # The first family that the options name applies. Without one, the address
  # decides.
  defp listen(:none), do: :gen_tcp.listen(0, [:binary, active: false])
  defp listen(:inet), do: :gen_tcp.listen(0, [:binary, :inet, active: false])
  defp listen(:inet6), do: :gen_tcp.listen(0, [:binary, :inet6, active: false])
  defp listen(:inet_first), do: :gen_tcp.listen(0, [:inet, :binary, :inet6, active: false])
  defp listen(:inet6_first), do: :gen_tcp.listen(0, [:inet6, :binary, :inet, active: false])
  defp listen(:loopback), do: :gen_tcp.listen(0, [:binary, active: false, ip: @ipv6])

  defp listen(:any),
    do: :gen_tcp.listen(0, [:binary, active: false, ip: {0, 0, 0, 0, 0, 0, 0, 0}])

  defp listen(:mapped),
    do: :gen_tcp.listen(0, [:binary, active: false, ip: {0, 0, 0, 0, 0, 0xFFFF, 0x7F00, 1}])

  defp reached(listener) do
    {:ok, port} = :inet.port(listener)
    ipv4 = served(listener, :gen_tcp.connect(@ipv4, port, [:binary, active: false], @timeout))
    ipv6 = served(listener, :gen_tcp.connect(@ipv6, port, [:binary, active: false], @timeout))
    {ipv4, ipv6}
  end

  defp served(_listener, {:error, reason}), do: reason

  defp served(listener, {:ok, client}) do
    {:ok, server} = :gen_tcp.accept(listener, @timeout)
    :ok = :gen_tcp.close(server)
    {:error, :closed} = :gen_tcp.recv(client, 0, @timeout)
    :gen_tcp.close(client)
  end

  # A listener on the IPv6 wildcard also holds its port for IPv4, and one on
  # the loopback address does not. The system chose the wildcard's port to be
  # free in both families, where earlier IPv4 connections can still hold one
  # that it chooses for the loopback address.
  defp share_port do
    {:ok, any} = listen(:any)
    {:ok, port} = :inet.port(any)
    neighbor = :gen_tcp.listen(port, [:binary, active: false, ip: @ipv4])
    report_error("IPv4 beside the IPv6 wildcard", neighbor)
    :ok = :gen_tcp.close(any)
    {:ok, loopback} = :gen_tcp.listen(port, [:binary, active: false, ip: @ipv6])
    {:ok, neighbor} = :gen_tcp.listen(port, [:binary, active: false, ip: @ipv4])
    report("IPv4 beside the IPv6 loopback", :inet.port(neighbor) == {:ok, port})
    :ok = :gen_tcp.close(neighbor)
    :ok = :gen_tcp.close(loopback)
  end

  defp refusals do
    IO.puts("listen on an address of the other family")
    refused(fn -> :gen_tcp.listen(0, [:binary, :inet6, active: false, ip: @ipv4]) end)
    refused(fn -> :gen_tcp.listen(0, [:binary, :inet, active: false, ip: @ipv6]) end)
    refused(fn -> :gen_tcp.listen(0, [:inet6, :binary, :inet, active: false, ip: @ipv4]) end)
    IO.puts("listen on a port out of range")
    refused(fn -> :gen_tcp.listen(65_536, [:binary, :inet6, active: false]) end)
    refused(fn -> :gen_tcp.listen(-1, [:binary, active: false, ip: @ipv6]) end)
    IO.puts("connect to an address of the other family")
    refused(fn -> :gen_tcp.connect(@ipv4, 1, [:binary, :inet6, active: false], @timeout) end)
    refused(fn -> :gen_tcp.connect(@ipv6, 1, [:binary, :inet, active: false], @timeout) end)
    refused(fn -> :gen_tcp.connect(@ipv6, 1, [:inet, :binary, :inet6, active: false]) end)
    # OTP checks the timeout, the address, its family and the port in turn.
    IO.puts("connect with several bad arguments")
    refused(fn -> :gen_tcp.connect({0, 0, 0, 256}, -1, [:binary, :inet6, active: false], -1) end)
    refused(fn -> :gen_tcp.connect({0, 0, 0, 256}, -1, [:binary, :inet6, active: false]) end)
    refused(fn -> :gen_tcp.connect(@ipv4, -1, [:binary, :inet6, active: false]) end)
    # The system finds both invalid, and only connect exits for that.
    IO.puts("link-local address without its scope")
    link = {0xFE80, 0, 0, 0, 0, 0, 0, 1}
    refused(fn -> :gen_tcp.listen(0, [:binary, active: false, ip: link]) end)
    refused(fn -> :gen_tcp.connect(link, 1, [:binary, active: false], @timeout) end)
  end

  # A valid address here is one for documentation, which no system has.
  defp listen_on(part) do
    refusal(fn ->
      :gen_tcp.listen(0, [:binary, active: false, ip: {0x2001, 0xDB8, 0, 0, 0, 0, 0, part}])
    end)
  end

  # A valid address here is a multicast one, which the system refuses at once.
  defp connect_to(part, timeout) do
    refusal(fn ->
      :gen_tcp.connect({part, 0, 0, 0, 0, 0, 0, 1}, 1, [:binary, :inet6, active: false], timeout)
    end)
  end

  defp refused(call), do: IO.inspect(refusal(call))

  defp refusal(call) do
    {:error, reason} = call.()
    {:error, reason}
  rescue
    ArgumentError -> :raised
  catch
    :exit, reason -> {:exit, reason}
  end

  # Restarts a server while its last connection still holds the port.
  defp restart(first, second) do
    {:ok, listener} = restartable(0, first)
    {:ok, port} = :inet.port(listener)
    connected = :gen_tcp.connect(@ipv6, port, [:binary, active: false], @timeout)
    :ok = served(listener, connected)
    :ok = :gen_tcp.close(listener)
    restarted(restartable(port, second))
  end

  defp restarted({:ok, listener}), do: :gen_tcp.close(listener)
  defp restarted({:error, reason}), do: reason

  defp restartable(port, true),
    do: :gen_tcp.listen(port, [:binary, :inet6, active: false, ip: @ipv6, reuseaddr: true])

  defp restartable(port, false),
    do: :gen_tcp.listen(port, [:binary, :inet6, active: false, ip: @ipv6, reuseaddr: false])

  defp report(label, result) do
    IO.puts(label)
    IO.inspect(result)
  end

  defp report_error(label, {:error, reason}), do: report(label, {:error, reason})
end
