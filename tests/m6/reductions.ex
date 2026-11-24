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
  end

  def mismatch do
    IO.puts("before")
    for value <- [1], reduce: 0 do
      :ok -> value
    end
  end

  defp start do
    IO.puts("initialize")
    1
  end
end
