defmodule NativeWindowsPassiveUdp do
  def main do
    ip = {127, 0, 0, 1}
    {:ok, sender} = :gen_udp.open(0, [:binary, active: false, ip: ip])
    {:ok, receiver} = :gen_udp.open(0, [:binary, active: false, ip: ip])
    {:ok, sender_port} = :inet.port(sender)
    {:ok, receiver_port} = :inet.port(receiver)

    {:error, :timeout} = :gen_udp.recv(receiver, 0, 25)
    IO.puts("finite receive timeout")

    :ok = :gen_udp.send(sender, ip, receiver_port, <<0, 255, 10, 128>>)
    {:ok, {^ip, ^sender_port, <<0, 255, 10, 128>>}} = :gen_udp.recv(receiver, 1, 0)
    IO.puts("received full binary datagram from the sender")

    :ok = :gen_udp.send(sender, ip, receiver_port, <<>>)
    {:ok, {^ip, ^sender_port, <<>>}} = :gen_udp.recv(receiver, 0, 2_000)
    IO.puts("received empty datagram")

    owner = self()

    spawn(fn ->
      send(owner, :waiting)
      send(owner, {:packet, :gen_udp.recv(receiver, 0, 2_000)})
    end)

    receive do
      :waiting -> :ok
    after
      2_000 -> raise "UDP receiver did not start"
    end

    :ok = :gen_udp.send(sender, ip, receiver_port, "wake")

    receive do
      {:packet, {:ok, {^ip, ^sender_port, "wake"}}} -> IO.puts("datagram woke a waiting actor")
    after
      2_000 -> raise "UDP datagram did not wake its receiver"
    end

    prefix = :binary.copy(<<171>>, 9_215) <> <<253>>
    :ok = :gen_udp.send(sender, ip, receiver_port, prefix)
    {:ok, {^ip, ^sender_port, ^prefix}} = :gen_udp.recv(receiver, 1, 2_000)
    IO.puts("received datagram at the default buffer size")

    :ok = :gen_udp.send(sender, ip, receiver_port, prefix <> <<252>>)
    report_large(:gen_udp.recv(receiver, 1, 2_000), sender_port, prefix)
    {:error, :timeout} = :gen_udp.recv(receiver, 0, 25)
    IO.puts("large datagram was consumed")

    IO.inspect(:gen_udp.send(sender, ip, receiver_port, :binary.copy(<<171>>, 65_508)))
    :ok = :gen_udp.send(sender, ip, receiver_port, "after")
    {:ok, {^ip, ^sender_port, "after"}} = :gen_udp.recv(receiver, 0, 2_000)
    IO.puts("received datagram after send error")

    :ok = :gen_udp.close(sender)
    :ok = :gen_udp.close(receiver)
  end

  defp report_large({:ok, {{127, 0, 0, 1}, port, data}}, port, prefix) do
    IO.inspect({:ok, byte_size(data), data == prefix})
  end

  defp report_large({:error, reason}, _port, _prefix), do: IO.inspect({:error, reason})
end
