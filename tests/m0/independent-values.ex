defmodule Independent.Values do
  def main do
    [first | rest] = [3, 5, 8]
    before = %{item: first, rest: rest}
    after_update = %{before | item: 13}
    %{item: current} = after_update

    IO.puts(before.item)
    IO.puts(current)
    IO.puts(after_update.rest === [5, 8])
    IO.puts([first | :end] === [3 | :end])
    IO.puts({1, [2.0]} == {1.0, [2]})
    IO.puts(%{1 => :int} === %{1.0 => :int})
  end
end
