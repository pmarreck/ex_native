defmodule Independent.Branches do
  def main do
    local = &tag/1
    remote = &Independent.Branches.double/1

    IO.puts(local.(1))
    IO.puts(local.(-1))
    IO.puts(remote.(6))

    IO.puts(select({:ok, 2}))
    IO.puts(select(:error))

    values = for n <- [1, 2, 3], n > 1, do: n * 2
    IO.puts(values == [4, 6])

    total =
      for <<n <- <<1, 2, 3>> >>, reduce: 0 do
        acc -> acc + n
      end

    IO.puts(total)
  end

  def double(n), do: n * 2

  defp tag(n) do
    cond do
      n > 0 -> "positive"
      n < 0 -> "negative"
      true -> "zero"
    end
  end

  defp select(input) do
    with {:ok, n} when is_integer(n) <- input,
         value = double(n) do
      value
    else
      :error -> 0
    end
  end
end
