defmodule NativeConditionals do
  def main do
    IO.puts(branch(List.first(System.argv(), nil)))
    IO.puts(unless false, do: "unless branch")
    IO.puts(nil || marked())
    IO.puts("left" || marked())
    IO.puts(false && marked())
    IO.puts(choose(0))
    IO.puts(choose(2))
    IO.puts(choose(-1))
  end

  def missing do
    IO.puts("before")

    cond do
      identity(false) -> "unexpected false"
      identity(nil) -> "unexpected nil"
    end
  end

  defp branch(value), do: if(value, do: "truthy", else: "falsy")

  defp choose(value) do
    cond do
      value > 1 -> "high"
      value === 0 -> "zero"
      value -> "truthy number"
    end
  end

  defp marked do
    IO.puts("right evaluated")
    "right"
  end

  defp identity(value), do: value
end

defmodule NativeCondScope do
  def main do
    [mode, text] = System.argv()
    outer = "outer"

    result =
      cond do
        mark(:first, mode == "first") ->
          {:first, outer}

        (size = mark(:size, byte_size(text))) > 0 ->
          read_size = fn -> size end
          {:size, read_size.()}

        (outer = mark(:binding, if(mode == "fallback", do: false, else: "inner"))) ->
          {:binding, outer}

        true ->
          {:fallback, outer}
      end

    IO.inspect(result)
    IO.puts(outer)
  end

  def loop do
    [number] = System.argv()
    IO.puts(bounce(String.to_integer(number)))
  end

  defp bounce(number) do
    cond do
      (next = number - 1) >= 0 -> bounce(next)
      true -> :done
    end
  end

  defp mark(label, result) do
    IO.puts(label)
    result
  end
end
