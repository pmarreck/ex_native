defmodule NativeStringSplit do
  def literal do
    [text] = System.argv()
    dump(String.split(text, "<", parts: 2))
  end

  def main do
    case System.argv() do
      ["binary"] -> dump(String.split(<<255, 0, 3, 0, 0>>, <<0>>))
      ["one", text, pattern] -> dump(String.split(text, pattern, parts: 1, trim: true))
      ["trim", text, pattern] -> dump(String.split(text, pattern, trim: true, parts: 3))
      ["first", text, pattern] -> dump(String.split(text, pattern, parts: 2, parts: 3, trim: false, trim: true))
      ["huge", text] -> dump(String.split(text, "|", parts: 1267650600228229401496703205376))
      ["effects", text, pattern] -> dump(String.split(announce("source", text), announce("pattern", pattern), parts: 2))
      [text, pattern] -> dump(String.split(text, pattern))
    end
  end

  defp dump(parts) do
    IO.puts(length(parts))
    Enum.each(parts, fn part -> IO.puts(inspect(part)) end)
  end

  defp announce(label, value) do
    IO.puts(label)
    value
  end
end
