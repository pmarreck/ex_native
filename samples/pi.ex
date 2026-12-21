defmodule StreamingPi do
  @max 1000

  def main do
    [input] = System.argv()
    places = String.to_integer(input)

    if places >= 0 and places <= @max do
      digits = stream() |> Enum.take(places + 1)
      IO.write(hd(digits))

      if places > 0 do
        IO.puts("." <> Enum.join(tl(digits)))
      else
        IO.puts("")
      end
    else
      IO.puts("Enter a number from 0 to #{@max}")
    end
  end

  def stream do
    stream({1, 0, 1, 1, 3, 3, 0})
  end

  def stream(start) do
    Stream.resource(
      fn -> start end,
      fn
        {q, r, t, k, n, l, c} when 4 * q + r - t < n * t ->
          {[n], {q * 10, 10 * (r - n * t), t, k,
                 div(10 * (3 * q + r), t) - 10 * n, l, c + 1}}

        {q, r, t, k, _n, l, c} ->
          {[], {q * k, (2 * q + r) * l, t * l, k + 1,
                div(q * 7 * k + 2 + r * l, t * l), l + 2, c}}
      end,
      fn s -> s end
    )
  end
end
