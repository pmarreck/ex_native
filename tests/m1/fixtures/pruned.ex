defmodule Hello do
  def main, do: IO.puts("hello world")

  def unreachable do
    spawn(fn -> IO.puts("should never run") end)
    IO.puts(340282366920938463463374607431768211456)
  end
end

defmodule UnreachedText do
  def float(value), do: Float.to_string(value)
  def graphemes, do: String.graphemes("é👩‍🔬")
  def regex, do: Regex.match?(~r/^\p{L}+$/u, "café")
  def words, do: String.split("one two")
end
