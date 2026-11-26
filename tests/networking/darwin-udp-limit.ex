defmodule NativeDarwinUdpLimit do
  def main do
    [size] = System.argv()
    ip = {127, 0, 0, 1}
    {:ok, sender} = :gen_udp.open(0, [:binary, active: false, ip: ip])
    {:ok, receiver} = :gen_udp.open(0, [:binary, active: false, ip: ip])
    {:ok, port} = :inet.port(receiver)

    large_packet = :binary.copy(<<171>>, String.to_integer(size))
    IO.inspect(:gen_udp.send(sender, ip, port, large_packet))

    :ok = :gen_udp.send(sender, ip, port, "ok")
    {:ok, {^ip, _sender_port, "ok"}} = :gen_udp.recv(receiver, 0, 500)
    IO.puts("received ok")

    :ok = :gen_udp.close(sender)
    :ok = :gen_udp.close(receiver)
  end
end
