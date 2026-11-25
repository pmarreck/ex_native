defmodule NativePrefix do
  def literal do
    IO.puts(String.starts_with?("abc", ["z", "ab"]))
    IO.puts(String.starts_with?("abc", []))
  end

  def main do
    case System.argv() do
      ["starts", subject, prefix] -> IO.puts(String.starts_with?(subject, prefix))
      ["list", subject | prefixes] -> IO.puts(String.starts_with?(subject, prefixes))
      ["dynamic", subject, prefix] ->
        selected = if prefix === "none", do: [], else: prefix
        IO.puts(String.starts_with?(subject, selected))
      ["replace", subject, prefix, replacement] ->
        IO.puts(inspect(String.replace_prefix(subject, prefix, replacement)))
      ["effects"] ->
        IO.puts(String.replace_prefix(mark("subject", "abc"), mark("prefix", "x"), mark("replacement", "z")))
      ["binary"] ->
        IO.puts(String.starts_with?(<<255, 0, 128>>, <<255, 0>>))
        IO.puts(inspect(String.replace_prefix(<<255, 0, 128>>, <<255, 0>>, "")))
    end
  end

  defp mark(label, value) do
    IO.puts(label)
    value
  end
end
