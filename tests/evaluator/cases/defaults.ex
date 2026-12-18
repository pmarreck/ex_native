defmodule EvalCase.Defaults do
  def run do
    {scale(3), scale(3, 7), bounds(4), bounds(1, 4), bounds(1, 4, 9)}
  end

  def scale(n, by \\ factor()), do: n * by
  defp factor, do: 2
  defp bounds(low \\ -1, n, high \\ 10), do: {low, n, high}
end

defmodule EvalCase.MacroDefaults do
  defmacrop add(value, extra \\ 1), do: quote(do: unquote(value) + unquote(extra))
  defguardp before_limit(value, limit \\ 10) when is_integer(value) and value < limit
  defp classify(n) when before_limit(n), do: :below
  defp classify(_), do: :at_or_above
  def run, do: {add(3), add(3, 2), classify(9), classify(10), before_limit(9, 9)}
end

defmodule EvalCase.LaterDefaults do

  def threshold(0), do: :zero
  def threshold(x, max \\ 10), do: x < max

  def pick(:first, _), do: :first
  def pick(x, fallback \\ :last), do: {x, fallback}

  defmacro grow(0), do: 100
  defmacro grow(x, y \\ 2), do: quote(do: unquote(x) + unquote(y))

  def run do
    {{threshold(0), threshold(2), threshold(2, 1)},
     {pick(:first), pick(:data), pick(:data, :changed)},
     {grow(0), grow(7), grow(0, 1)}}
  end
end
