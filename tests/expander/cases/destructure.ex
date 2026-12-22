defmodule DestructureProbe do
  def run do
    IO.inspect(split([:left, :right, :extra]))
    IO.inspect(split([:only]))
    IO.inspect(split([]))
    IO.inspect(split(nil))
    IO.inspect(dropped())
    IO.inspect(pair([{:x, 9}, :ignored]))
  end

  defp split(values) do
    result = destructure [first, second], values
    {first, second, result}
  end

  defp observe do
    IO.puts("evaluated")
    [:discarded]
  end

  defp dropped, do: destructure([], observe())

  defp pair(values) do
    destructure [{key, value}, _], values
    {key, value}
  end
end
