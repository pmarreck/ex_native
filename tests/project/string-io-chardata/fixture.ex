defmodule StringIoChardataOracle do
  # Writes nested, improper, malformed, and invalid chardata through StringIO
  # devices and records each reply and the device contents afterwards, so a
  # failed write shows exactly what reached the buffer.
  def main do
    for {label, data} <- cases() do
      unicode(label, data)
      raw(label, data)
      latin1(label, data)
    end

    IO.puts("completed")
  end

  defp cases do
    [
      {:empty_list, []},
      {:empty_nested, [[], ""]},
      {:nested, ["a", [?b, ["c"]], ?d]},
      {:improper_binary, [?a | "bc"]},
      {:nested_improper, [["x" | "y"], ?z]},
      {:latin1_range, [?é, "é"]},
      {:beyond_latin1, [0x100, "ok"]},
      {:malformed_binary, ["ok", <<255>>]},
      {:truncated_binary, [<<0xC3>>, "z"]},
      {:invalid_atom, [?a, :bad]},
      {:invalid_tail, [?a | :bad]},
      {:out_of_range, [?a, 0x110000]},
      {:negative, [-1]},
      {:surrogate, [0xD800]}
    ]
  end

  defp unicode(label, data) do
    {:ok, device} = StringIO.open("")
    result =
      try do
        {:ok, IO.write(device, data)}
      rescue
        _ in ArgumentError -> {:raised, ArgumentError}
        _ in ErlangError -> {:raised, ErlangError}
      end

    IO.inspect({:unicode, label, result, StringIO.contents(device)})
    StringIO.close(device)
  end

  defp raw(label, data) do
    {:ok, device} = StringIO.open("")
    reply = :io.request(device, {:put_chars, :unicode, data})
    IO.inspect({:raw, label, reply, StringIO.contents(device)})
    StringIO.close(device)
  end

  defp latin1(label, data) do
    {:ok, device} = StringIO.open("", encoding: :latin1)
    reply = :io.request(device, {:put_chars, :unicode, data})
    IO.inspect({:latin1, label, reply, StringIO.contents(device)})
    StringIO.close(device)
  end
end
