defmodule EnumSumContract do
  def bounded do
    IO.inspect({Enum.sum([]), Enum.sum([1, -3, 7])})
  end

  def wide do
    IO.inspect(Enum.sum([9_223_372_036_854_775_807, 1]))
    IO.inspect(Enum.sum([-9_223_372_036_854_775_808, -1]))
  end
end
