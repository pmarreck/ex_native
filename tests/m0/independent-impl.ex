defmodule Nested.Sample do
  defstruct [:label]

  defimpl String.Chars do
    def to_string(%@for{label: label}), do: label
    def copy, do: %@for{}
    def identity, do: {@for, @protocol, __MODULE__, __ENV__.context_modules}
  end

  defimpl List.Chars, for: __MODULE__ do
    def to_charlist(item), do: String.to_charlist(item.label)
  end

  defimpl Inspect, for: __MODULE__, do: (def inspect(_term, _opts), do: "sample")

  def name, do: __MODULE__
end

defmodule Nested.Entry do
  def main do
    item = %Nested.Sample{label: "nested"}
    IO.puts(to_string(item))
    IO.inspect(to_charlist(item))
    IO.inspect(item)
    IO.inspect(String.Chars.Nested.Sample.copy().label)
    IO.inspect(String.Chars.Nested.Sample.identity())
    IO.inspect(Nested.Sample.name() == :"Elixir.Nested.Sample")
    IO.inspect(to_charlist(:hello) == ~c"hello")
    IO.inspect(to_charlist(nil) == [])
    IO.inspect(to_charlist(false) == ~c"false")
    IO.inspect(to_charlist(12) == ~c"12")
    IO.inspect(to_charlist(1.5) == ~c"1.5")
    IO.inspect(to_charlist("hi世") == [104, 105, 19990])
    IO.inspect(to_charlist([97, "hello"]) == [97, "hello"])
    IO.inspect(to_charlist([12 | 3]) == [12 | 3])
    IO.inspect(List.Chars.to_charlist(subject(item)))
  end

  defp subject(item) do
    IO.puts("choose")
    if System.argv() == [], do: item, else: "binary"
  end
end
