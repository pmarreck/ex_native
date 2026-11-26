defmodule NativeNestedGroup do
  defstruct [:word, :separator]
end

defimpl Inspect, for: NativeNestedGroup do
  alias Inspect.Algebra, as: A

  def inspect(%NativeNestedGroup{word: word, separator: separator}, _opts) do
    A.group(
      A.concat(
        word,
        A.concat(A.nest(later(separator), 3), A.concat(A.break("~"), "after"))
      )
    )
  end

  defp later(separator) do
    A.concat(
      A.break(separator),
      A.concat("right", A.nest(A.concat(A.break(), "tail"), 2))
    )
  end
end

defmodule NativeNestedFlat do
  defstruct []
end

defimpl Inspect, for: NativeNestedFlat do
  alias Inspect.Algebra, as: A
  def inspect(_term, _opts), do: A.group(A.concat("before", A.nest("flat", 4)))
end

defmodule NativeNestedModes do
  defstruct [:word, :separator]
end

defimpl Inspect, for: NativeNestedModes do
  alias Inspect.Algebra, as: A

  def inspect(%NativeNestedModes{word: word, separator: separator}, _opts) do
    A.group(
      A.concat(
        word,
        A.concat(A.nest(later(separator), 3, :always), A.concat(A.break("~"), "after"))
      )
    )
  end

  defp later(separator) do
    A.concat(
      A.break(separator),
      A.concat("right", A.nest(A.concat(A.break(""), "tail"), 2, :break))
    )
  end
end

defmodule NativeNestInspect do
  alias Inspect.Algebra, as: A

  def main do
    [word, separator] = System.argv()
    nested = %NativeNestedGroup{word: word, separator: separator}

    IO.puts(inspect(nested, pretty: true, width: 0))
    IO.puts(inspect(nested, pretty: true, width: 6))
    IO.puts(inspect(nested, pretty: true, width: 20))
    IO.puts(inspect(nested, pretty: true, width: 80))
    IO.puts(inspect(nested))
    IO.puts(inspect(nested, pretty: true, width: :infinity))
    IO.puts(inspect({:prefix, nested, :suffix}, pretty: true, width: 9))
    IO.puts(inspect({nested, -1, :tail}, pretty: true, width: 16))
    IO.puts(inspect({nested, nested}, pretty: true, width: 80))
    IO.puts(inspect(%NativeNestedFlat{}, pretty: true, width: 0))
    IO.puts(inspect({:before, %NativeNestedFlat{}, :after}, pretty: true, width: 6))
    IO.puts(inspect(A.nest("plain", 0)))
    IO.puts(inspect(A.nest("plain", 4)))
    IO.puts(IO.inspect(nested, width: 6).word)

    modes = %NativeNestedModes{word: word, separator: separator}
    IO.puts(inspect(modes, pretty: true, width: 0))
    IO.puts(inspect(modes, pretty: true, width: 20))
    IO.puts(inspect(modes, pretty: true, width: 80))
    IO.puts(inspect(modes, pretty: true, width: :infinity))
    IO.puts(inspect({:prefix, modes, :suffix}, pretty: true, width: 9))
    IO.puts(inspect(A.nest("plain", 2, :always)))
    IO.puts(inspect(mode()))
    IO.puts(inspect(A.nest("plain", 0, :break)))
  end

  def cursor, do: A.nest("plain", :cursor)

  def reset, do: A.nest("plain", :reset)

  def negative, do: A.nest("plain", -1)

  def dynamic do
    level =
      case System.argv() do
        [] -> 1
        _ -> 2
      end

    A.nest("plain", level)
  end

  def mode, do: A.nest("plain", 2, :break)

  def dynamic_mode do
    mode = if System.argv() == [], do: :always, else: :break
    A.nest("plain", 2, mode)
  end

  def invalid_mode, do: A.nest("plain", 2, :flat)

  def inner_group, do: A.nest(A.group("plain"), 2)
end
