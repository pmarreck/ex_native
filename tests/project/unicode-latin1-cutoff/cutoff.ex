defmodule Latin1Cutoff do
  def main do
    observe(padded(8191, "Ātail"))
    observe(padded(8190, "Ātail"))
    observe(padded(8192, "Ātail"))
    observe(padded(8193, "Ātail"))
    observe(padded(8191, "Ā"))
    observe(padded(8191, <<0xF0, 0x82>>))
    observe(padded(8191, <<0xE2, 0xFF, 0xAC, 0x61>>))
    observe(padded(8189, <<0xEF, 0x80, 0x80, 0x61>>))
    observe(padded(8191, <<"é", padded(8191, "Ātail")::binary>>))
    observe(padded(8191, <<"é", :binary.copy("x", 8192)::binary>>))
    observe(:binary.copy("x", 8193))
    observe("okĀtail")
    IO.puts("complete")
  end

  defp padded(length, suffix) do
    prefix = :binary.copy("x", length)
    <<prefix::binary, suffix::binary>>
  end

  defp observe(input) do
    case :unicode.characters_to_binary(input, :unicode, :latin1) do
      {:error, prefix, remainder} -> IO.inspect({byte_size(prefix), remainder})
      {:incomplete, prefix, remainder} -> IO.inspect({:incomplete, byte_size(prefix), remainder})
      binary when is_binary(binary) -> IO.inspect({:ok, byte_size(binary), :binary.at(binary, 8191)})
    end
  end
end
