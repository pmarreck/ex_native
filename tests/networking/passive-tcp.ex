defmodule NativePassiveTcp do
  def main do
    ip = {127, 0, 0, 1}
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, packet: :raw, ip: ip])
    {:ok, port} = :inet.port(listener)
    report("ephemeral port", port > 0 and port <= 65_535)
    report_socket_error("duplicate bind", :gen_tcp.listen(port, [:binary, active: false, packet: :raw, ip: ip]))
    report("send on listener", :gen_tcp.send(listener, "x"))
    report("recv on listener", :gen_tcp.recv(listener, 0, 0))
    report("shutdown on listener", :gen_tcp.shutdown(listener, :write))
    report_socket_error("empty accept, zero", :gen_tcp.accept(listener, 0))
    report_socket_error("empty accept, finite", :gen_tcp.accept(listener, 25))

    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], 500)
    {:ok, server} = :gen_tcp.accept(listener, 0)
    report("accepted port", :inet.port(server) == {:ok, port})
    {:ok, local_port} = :inet.port(client)
    report("client port", local_port > 0 and local_port <= 65_535 and local_port != port)

    report("empty raw recv, zero", :gen_tcp.recv(server, 0, 0))
    report("empty exact recv, finite", :gen_tcp.recv(server, 1, 25))
    :ok = :gen_tcp.send(client, "ab")
    report("partial exact recv, finite", :gen_tcp.recv(server, 4, 25))
    report("partial exact recv, zero", :gen_tcp.recv(server, 4, 0))
    :ok = :gen_tcp.send(client, "cd")
    report("resumed exact recv, infinity", :gen_tcp.recv(server, 4, :infinity))

    :ok = :gen_tcp.send(client, "ef")
    report("partial exact recv before drain", :gen_tcp.recv(server, 4, 25))
    report("drain partial with raw recv", :gen_tcp.recv(server, 0, 500))
    :ok = :gen_tcp.send(client, <<0, 255, 20>>)
    report("binary data, default timeout", :gen_tcp.recv(server, 3))

    report("shutdown write", :gen_tcp.shutdown(client, :write))
    report("repeat shutdown write", :gen_tcp.shutdown(client, :write))
    report("send before observing EOF", :gen_tcp.send(server, "yes"))
    report("recv after own write shutdown", :gen_tcp.recv(client, 3, 500))
    report("raw EOF", :gen_tcp.recv(server, 0, :infinity))
    report("read after EOF", :gen_tcp.recv(server, 1, 0))
    report("port after EOF", :inet.port(server))
    report("first send after EOF", :gen_tcp.send(server, "x"))
    report("second send after EOF", :gen_tcp.send(server, "x"))
    report("close after EOF", :gen_tcp.close(server))
    report("explicitly closed port", :inet.port(server))
    :ok = :gen_tcp.close(client)

    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw])
    {:ok, server} = :gen_tcp.accept(listener)
    :ok = :gen_tcp.send(client, "tail")
    :ok = :gen_tcp.shutdown(client, :write)
    report("exact recv short at EOF", :gen_tcp.recv(server, 5, :infinity))
    report("raw recv after short EOF", :gen_tcp.recv(server, 0, 25))
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(server)

    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], :infinity)
    {:ok, server} = :gen_tcp.accept(listener, :infinity)
    report("close open socket", :gen_tcp.close(server))
    report("repeat close socket", :gen_tcp.close(server))
    report("recv after close", :gen_tcp.recv(server, 0, 0))
    report("repeat recv after close", :gen_tcp.recv(server, 0, 0))
    report("send after close", :gen_tcp.send(server, "x"))
    report("shutdown after close", :gen_tcp.shutdown(server, :write))
    report("peer exact EOF", :gen_tcp.recv(client, 1, 500))
    report("peer raw after exact EOF", :gen_tcp.recv(client, 0, 0))
    :ok = :gen_tcp.close(client)

    report("close listener", :gen_tcp.close(listener))
    report("repeat close listener", :gen_tcp.close(listener))
    report_socket_error("accept closed listener", :gen_tcp.accept(listener, 0))
    report("port on closed listener", :inet.port(listener))
    report_socket_error("connect refused", :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], 500))
  end

  defp report(label, result) do
    IO.puts(label)
    IO.inspect(result)
  end

  defp report_socket_error(label, {:error, reason}), do: report(label, {:error, reason})
end
