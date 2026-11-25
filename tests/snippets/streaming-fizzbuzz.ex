defmodule StreamingFizzBuzz do
  def from(start) do
    Stream.resource(
      fn -> {start, fizzbuzznum(start)} end,
      fn({n, _}) ->
        t = {n+1, fizzbuzznum(n+1)}
        { [t], t }
      end,
      fn({n, fb}) ->
        {n, fb}
      end
    )
  end

  @doc """
  Simplest interface. Takes the first N fizzbuzzes.
  """
  def first(num) do
    take(num) |> Enum.map(fn({_, fb}) -> fb end)
  end

  @doc """
  Returns a fizzbuzz tuple stream starting with 0 up to num.
  """
  def take(num) do
    take(0, num)
  end

  @doc """
  Returns a fizzbuzz tuple stream starting with start up to num.
  """
  def take(start, num) do
    from(start) |> Enum.take(num)
  end

  defp fizzbuzznum(n) when rem(n, 15) == 0 do
    "fizzbuzz"
  end
  defp fizzbuzznum(n) when rem(n, 5) == 0 do
    "buzz"
  end
  defp fizzbuzznum(n) when rem(n, 3) == 0 do
    "fizz"
  end
  defp fizzbuzznum(n) do
    to_string n
  end

end


defmodule OriginalStreamingFizzBuzz do
  def main do
    [start, count] = System.argv()
    start = String.to_integer(start)
    count = String.to_integer(count)
    IO.puts(inspect(StreamingFizzBuzz.take(start, count)))
    IO.puts(inspect(StreamingFizzBuzz.first(count)))
  end
end
