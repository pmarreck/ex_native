defmodule NativeGroupedText do
  defstruct [:word, :separator]
end

defimpl Inspect, for: NativeGroupedText do
  alias Inspect.Algebra

  def inspect(%NativeGroupedText{word: word, separator: separator}, _opts) do
    Algebra.group(fragments(word, separator))
  end

  defp fragments(word, separator) do
    Algebra.concat(
      word,
      Algebra.concat(Algebra.break(separator), Algebra.concat("right", Algebra.concat(Algebra.break(), "tail")))
    )
  end
end

defmodule NativeGroupedEmpty do
  defstruct []
end

defimpl Inspect, for: NativeGroupedEmpty do
  def inspect(_term, _opts), do: Inspect.Algebra.group(Inspect.Algebra.break(""))
end

defmodule NativeGroupedInspect do
  def main do
    [word, separator] = System.argv()
    grouped = %NativeGroupedText{word: word, separator: separator}

    IO.puts(inspect(grouped))
    IO.puts(inspect(grouped, pretty: true, width: 6))
    IO.puts(inspect(grouped, pretty: true, width: 80))
    IO.puts(inspect(grouped, pretty: true, width: :infinity))
    IO.puts(inspect({:prefix, grouped, :suffix}))
    IO.puts(inspect({:prefix, grouped, :suffix}, pretty: true, width: 9))
    IO.puts(inspect({grouped, -1, :tail}, pretty: true, width: 13))
    IO.puts(inspect({grouped, grouped}, pretty: true, width: 80))
    IO.puts(inspect({%NativeGroupedEmpty{}}, pretty: true, width: 0))
    IO.inspect(grouped, width: 6)
    IO.puts(inspect(Inspect.Algebra.break(separator)))
  end

  def finite_list do
    IO.puts(inspect([%NativeGroupedText{word: "left", separator: "~"}], pretty: true, width: 9))
  end

  def inner_group do
    Inspect.Algebra.group(Inspect.Algebra.group("text"))
  end
end
