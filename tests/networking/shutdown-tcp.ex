defmodule NativeTcpShutdown do
  def main do
    ip = {127, 0, 0, 1}
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, packet: :raw, ip: ip])
    {:ok, port} = :inet.port(listener)

    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], 500)
    {:ok, server} = :gen_tcp.accept(listener, 500)
    report("shutdown read", :gen_tcp.shutdown(server, :read))
    report("send after read shutdown, before observing EOF", :gen_tcp.send(server, "r"))
    report("peer recv after read shutdown", :gen_tcp.recv(client, 1, 500))
    report("recv after read shutdown", :gen_tcp.recv(server, 0, 500))
    report("recv again after read shutdown", :gen_tcp.recv(server, 0, 0))
    report("send after read shutdown, after observing EOF", :gen_tcp.send(server, "x"))
    :ok = :gen_tcp.close(server)
    :ok = :gen_tcp.close(client)

    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], 500)
    {:ok, server} = :gen_tcp.accept(listener, 500)
    report("shutdown read_write", :gen_tcp.shutdown(server, :read_write))
    report("recv after read_write shutdown", :gen_tcp.recv(server, 0, 500))
    report("recv again after read_write shutdown", :gen_tcp.recv(server, 0, 0))
    report("send after read_write shutdown", :gen_tcp.send(server, "x"))
    report("send again after read_write shutdown", :gen_tcp.send(server, "x"))
    report("peer EOF after read_write shutdown", :gen_tcp.recv(client, 0, 500))
    :ok = :gen_tcp.close(server)
    :ok = :gen_tcp.close(client)

    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], 500)
    {:ok, server} = :gen_tcp.accept(listener, 500)
    :ok = :gen_tcp.shutdown(client, :write)
    report("send after write shutdown", :gen_tcp.send(client, "x"))
    report("send again after write shutdown", :gen_tcp.send(client, "x"))
    report("recv after failed send", :gen_tcp.recv(client, 0, 0))
    report("recv again after failed send", :gen_tcp.recv(client, 0, 0))
    report("shutdown after failed send", :gen_tcp.shutdown(client, :write))
    report("peer EOF after failed send", :gen_tcp.recv(server, 0, 500))
    :ok = :gen_tcp.close(server)
    :ok = :gen_tcp.close(client)

    :ok = :gen_tcp.close(listener)
  end

  defp report(label, result) do
    IO.puts(label)
    IO.inspect(result)
  end
end
