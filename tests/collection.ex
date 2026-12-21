defmodule Collection do
  def main do
    [input] = System.argv()
    n = String.to_integer(input)
    seed = {:s, [0]}
    # Keep a partially built tuple and a pending addition across calls.
    IO.inspect({seed, left(n, seed, {seed, seed}), n + sum(n, 0), seed})
  end

  defp left(0, _seed, state), do: state
  defp left(n, seed, _state) do
    item = {seed, [n, n + 1]}
    right(n - 1, seed, {item, item})
  end

  defp right(0, _seed, state), do: state
  defp right(n, seed, _state) do
    item = {seed, [n, n + 2]}
    left(n - 1, seed, {item, item})
  end

  defp sum(0, acc), do: acc
  defp sum(n, acc), do: sum(n - 1, acc + n)
end
