defmodule NativeTcpIodata do
  def main do
    ip = {127, 0, 0, 1}
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, packet: :raw, ip: ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], 500)
    {:ok, server} = :gen_tcp.accept(listener, 500)

    body = "hello"
    length = Integer.to_string(byte_size(body))
    head = ["HTTP/1.1 200 OK\r\n", "content-length: ", length, [?\r, ?\n], ~c"\r\n"]
    exchange("HTTP reply", client, server, [head, body], 43)
    exchange("flat binary", client, server, "ab", 2)
    exchange("binaries", client, server, ["ab", "", "c"], 3)
    exchange("bytes", client, server, [0, 10, 255], 3)
    exchange("nested", client, server, [?a, [], ["b", [?c, <<0, 255>>]], ?d], 6)
    exchange("recursive", client, server, nested(64), 1)
    exchange("improper", client, server, ["a" | "b"], 2)
    exchange("nested improper", client, server, [?a, [?b | "c"] | <<0, 255>>], 5)
    exchange("unaligned binary", client, server, [?< | shifted(<<1::1, 0, 255, 33>>)], 4)
    exchange("empty list", client, server, [], 0)
    exchange("empty parts", client, server, [[], "", [[] | ""]], 0)
    # The packet is itself an element of the list the driver gets.
    exchange("bare byte", client, server, ?A, 1)

    exchange("bare integer", client, server, 256, 0)
    exchange("large byte", client, server, ["ab", 256], 0)
    exchange("negative byte", client, server, [?a, [-1]], 0)
    exchange("integer tail", client, server, [1 | 255], 0)
    exchange("atom", client, server, :bad, 0)
    exchange("atom element", client, server, ["ab", :bad], 0)
    exchange("atom tail", client, server, ["ab" | :bad], 0)
    exchange("tuple element", client, server, [?a, {"b"}], 0)
    exchange("bits", client, server, <<1::1>>, 0)
    exchange("bits element", client, server, ["ab", <<1::1>>], 0)

    for kind <- [:binary, :list, :improper, :byte, :atom, :tail] do
      {payload, size} = selected(kind)
      exchange(kind, client, server, payload, size)
    end

    report("list to a listener", :gen_tcp.send(listener, ["x"]))
    report("invalid list to a listener", :gen_tcp.send(listener, [256]))

    :ok = :gen_tcp.close(client)
    report("nothing left to read", :gen_tcp.recv(server, 0, 500))
    report("invalid list after EOF", :gen_tcp.send(server, [256]))
    report("first list after EOF", :gen_tcp.send(server, ["x"]))
    report("invalid list after that", :gen_tcp.send(server, [256]))
    report("second list after EOF", :gen_tcp.send(server, ["x"]))
    :ok = :gen_tcp.close(server)
    report("invalid list after close", :gen_tcp.send(server, [256]))
    report("list after close", :gen_tcp.send(server, ["x"]))
    :ok = :gen_tcp.close(listener)
  end

  # The marker shows that a send wrote its whole payload, and no part of one
  # it refused.
  defp exchange(label, client, server, payload, size) do
    report(label, :gen_tcp.send(client, payload))
    :ok = :gen_tcp.send(client, "|")
    {:ok, received} = :gen_tcp.recv(server, size + 1, 500)
    IO.inspect(received)
  end

  # Payloads whose layout the caller learns only as it runs.
  defp selected(:binary), do: {"flat", 4}
  defp selected(:list), do: {["li", [?s, "t"]], 4}
  defp selected(:improper), do: {[?t | "ail"], 4}
  defp selected(:byte), do: {?b, 1}
  defp selected(:atom), do: {:bad, 0}
  defp selected(:tail), do: {["ab" | :bad], 0}

  defp nested(0), do: [255]
  defp nested(depth), do: [nested(depth - 1)]

  defp shifted(<<_::1, rest::binary>>), do: rest

  defp report(label, result) do
    IO.puts(label)
    IO.inspect(result)
  end
end
