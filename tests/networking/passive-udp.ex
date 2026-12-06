defmodule NativePassiveUdp do
  def main do
    ip = {127, 0, 0, 1}
    {:ok, sender} = :gen_udp.open(0, [:binary, active: false, ip: ip])
    {:ok, receiver} = :gen_udp.open(0, [:binary, active: false, ip: ip])
    true = :erlang.is_port(sender)
    true = :erlang.is_port(receiver)
    {:ok, sender_port} = :inet.port(sender)
    {:ok, receiver_port} = :inet.port(receiver)

    report(
      "distinct ephemeral ports",
      valid_port(sender_port) and valid_port(receiver_port) and
        sender_port != receiver_port
    )

    report_socket_error("duplicate bind", :gen_udp.open(receiver_port, [:binary, active: false, ip: ip]))
    report("empty queue, zero timeout", :gen_udp.recv(receiver, 0, 0))
    report("empty queue, finite timeout", :gen_udp.recv(receiver, 1, 25))

    :ok = :gen_udp.send(sender, ip, receiver_port, <<0, 255, 10, 128>>)

    report_packet(
      "queued packet, zero timeout and short length",
      :gen_udp.recv(receiver, 2, 0),
      sender_port
    )

    :ok = :gen_udp.send(receiver, ip, sender_port, <<>>)

    report_packet(
      "empty packet from the other port",
      :gen_udp.recv(sender, 1, 500),
      receiver_port
    )

    :ok = :gen_udp.send(sender, ip, receiver_port, "a")
    :ok = :gen_udp.send(sender, ip, receiver_port, "bc")

    report_packet(
      "first packet, long length and infinity",
      :gen_udp.recv(receiver, 100, :infinity),
      sender_port
    )

    report_packet("second packet, default timeout", :gen_udp.recv(receiver, 0), sender_port)
    report("queue after two packets", :gen_udp.recv(receiver, 0, 0))

    prefix = :binary.copy(<<171>>, 9_215)
    limit = prefix <> <<254>>
    :ok = :gen_udp.send(sender, ip, receiver_port, limit)

    report_prefix(
      "packet at the default buffer size",
      :gen_udp.recv(receiver, 1, 500),
      sender_port,
      limit
    )

    :ok = :gen_udp.send(sender, ip, receiver_port, prefix <> <<253, 252>>)

    report_prefix(
      "oversized packet, truncated at the default buffer",
      :gen_udp.recv(receiver, 1, 500),
      sender_port,
      prefix <> <<253>>
    )

    report("no second packet after truncation", :gen_udp.recv(receiver, 0, 0))

    report("negative receive length", :gen_udp.recv(receiver, -1, 0))
    report("receive length over uint32", :gen_udp.recv(receiver, 4_294_967_296, 0))
    report("negative timeout", :gen_udp.recv(receiver, 0, -1))
    report("finite timeout at the infinity sentinel", :gen_udp.recv(receiver, 0, 4_294_967_295))
    :ok = :gen_udp.send(sender, ip, receiver_port, "bound")

    report_packet(
      "maximum receive length and finite timeout",
      :gen_udp.recv(receiver, 4_294_967_295, 4_294_967_294),
      sender_port
    )

    report("close open socket", :gen_udp.close(receiver))
    report("repeat close", :gen_udp.close(receiver))
    report("recv after close", :gen_udp.recv(receiver, 0, 0))
    report("send after close", :gen_udp.send(receiver, ip, sender_port, "x"))
    report("port after close", :inet.port(receiver))
    :ok = :gen_udp.close(sender)
  end

  defp valid_port(port), do: port > 0 and port <= 65_535

  defp report_packet(label, {:ok, {address, port, data}}, source_port) do
    report(label, {:ok, {address, port == source_port, data}})
  end

  defp report_prefix(label, {:ok, {address, port, data}}, source_port, expected) do
    report(label, {:ok, {address, port == source_port, byte_size(data), data == expected}})
  end

  defp report_socket_error(label, {:error, reason}), do: report(label, {:error, reason})

  defp report(label, result) do
    IO.puts(label)
    IO.inspect(result)
  end
end
