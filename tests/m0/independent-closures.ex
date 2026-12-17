defmodule Independent.Closures do
  def main do
    value = "outer"
    make = fn arg ->
      fn ->
        {value, arg}
      end
    end
    nested = make.("inner")
    value = "new"
    {first, second} = nested.()
    IO.puts(first)
    IO.puts(second)
    IO.puts(value)

    test = fn
      ^value -> true
      _ -> false
    end
    IO.puts(test.("old"))
    IO.puts(test.("new"))
    IO.puts(__exnative_fn_0("named"))
    IO.puts(inspect({:callbacks, [nested, test]}))
  end

  defp __exnative_fn_0(x), do: x
end
