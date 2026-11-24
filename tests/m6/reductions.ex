defmodule NativeReductions do
  def main do
    total =
      for number <- [1, 2, 3, 4], number !== 2, reduce: start() do
        accumulator when accumulator < 5 ->
          IO.puts(number)
          accumulator + number

        accumulator ->
          IO.puts("later clause")
          accumulator + number
      end

    IO.puts(total)

    empty = for _ <- [], reduce: start() do
      accumulator -> accumulator
    end
    IO.puts(empty)

    bytes = for <<byte <- payload()>>, reduce: start() do
      accumulator -> accumulator + byte
    end
    IO.puts(bytes)
  end

  def mismatch do
    IO.puts("before")
    for value <- [1], reduce: 0 do
      :ok -> value
    end
  end

  def layouts do
    result =
      for word <- words(), reduce: seed() do
        :unset ->
          IO.puts("first")
          word

        previous when is_binary(previous) ->
          IO.puts("second")
          {:pair, previous, word}

        {:pair, first, _previous} ->
          IO.puts("later")
          {:pair, first, word}
      end

    case result do
      :unset -> IO.puts(:unset)
      only when is_binary(only) -> IO.puts(only)
      {:pair, first, last} ->
        IO.puts(first)
        IO.puts(last)
    end
  end

  def unbounded_layout do
    for _ <- System.argv(), reduce: [] do
      accumulator -> [accumulator]
    end
  end

  defp seed do
    IO.puts("seed")
    :unset
  end

  defp words do
    IO.puts("words")
    System.argv()
  end

  defp payload do
    IO.puts("payload")
    <<1, 2>>
  end

  defp start do
    IO.puts("initialize")
    1
  end
end
