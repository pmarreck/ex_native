defmodule NativeRangeContract do
  def main do
    IO.inspect(Range.new(-2, 4))
    IO.inspect(Range.new(4, -2))
    for {first, last, step} <- [{-5, 8, 3}, {8, -5, -3}, {4, 4, 5}, {4, 4, -5},
                                {0, -1, 2}, {-9, 9, -5}, {0, 0, 1}] do
      range = Range.new(first, last, step)
      IO.inspect({range, Range.size(range), Range.to_list(range)})
      for count <- [-20, -3, -1, 0, 1, 3, 20] do
        IO.inspect({count, Range.split(range, count), Range.shift(range, count)})
      end
    end

    for {first, last, step} <- [{1, 100, 14}, {8, 100, 21}, {57, -1, -14},
                                {1, 28, 14}, {8, 28, 21}, {27, 11, -3},
                                {30, 0, -7}, {-5, -7, 2}, {32, 1, -1}],
        {other_first, other_last, other_step} <- [{0, 5, 1}, {14, -2, -2},
                                                  {8, 100, 21}, {-3, -6, -1}] do
      left = Range.new(first, last, step)
      right = Range.new(other_first, other_last, other_step)
      IO.inspect({left, right, Range.disjoint?(left, right), Range.disjoint?(right, left)})
    end

    # Intersecting these ranges by traversal would be impractical.
    left = Range.new(1, 1_000_000_000_000_000_000_000, 6)
    right = Range.new(-2, 1_000_000_000_000_000_000_000, 4)
    IO.inspect({Range.disjoint?(left, right), Range.size(left)})
    IO.inspect({Range.disjoint?(Range.new(3, 3, -4), Range.new(0, 13, 3)),
      Range.disjoint?(Range.new(3, 3, -1), Range.new(0, 13, 1))})
    :ok
  end
end
