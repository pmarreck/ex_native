defmodule NativeStdlibEnum do
  def main do
    transformations()
    ordering()
    predicates()
    selection()
    reductions()
  end

  def transformations do
    IO.inspect(Enum.map([2, 3, 4], &(&1 * 2)))
    IO.inspect(Enum.map(Range.new(9, 3, -3), &(&1 + 1)))
    IO.inspect(Enum.filter([7, 10, 11], &(rem(&1, 2) == 0)))
    IO.inspect(Enum.flat_map([2, 3, 4], &[&1, -&1]))
    IO.inspect(Enum.each([2, 4], fn item -> IO.inspect({:each, item}) end))
    IO.inspect(Enum.join(["east", "west"]))
    IO.inspect(Enum.join(["east", "west"], ":"))
    IO.inspect(Enum.map_join([2, 4], ":", fn item -> Integer.to_string(item * 2) end))
  end

  def ordering do
    IO.inspect(Enum.reverse([3, 2, 1, 3]))
    IO.inspect(Enum.sort([3, 2, 1, 3]))
    IO.inspect(Enum.uniq([3, 2, 1, 3]))
    IO.inspect(Enum.dedup([3, 3, 1, 3, 3]))
    IO.inspect(Enum.sort(Enum.shuffle([3, 2, 1, 3])))
    IO.inspect({Enum.min([3, 2, 1, 3]), Enum.max([3, 2, 1, 3])})
  end

  def predicates do
    IO.inspect(Enum.find_index([7, 10, 11], &(rem(&1, 2) == 0)))
    IO.inspect(Enum.find_index([7, 10, 11], &(&1 > 12)))
    IO.inspect(Enum.split_with([7, 10, 11, 10, 7], &(rem(&1, 2) == 0)))
  end

  def selection do
    IO.inspect({Enum.take([2, 4, 6], 2), Enum.take([2, 4, 6], -2)})
    IO.inspect({Enum.take([2, 4, 6], 0), Enum.take([2, 4, 6], 8)})
    IO.inspect({Enum.fetch([2, 4, 6], 0), Enum.fetch([2, 4, 6], -1)})
    IO.inspect({Enum.fetch([2, 4, 6], 3), Enum.fetch([2, 4, 6], -4)})
  end

  def reductions do
    IO.inspect(Enum.reduce([5, 6, 7], 0, fn item, acc -> 10 * acc + item end))
    IO.inspect(Enum.reduce([], 10, fn item, acc -> 10 * acc + item end))
    IO.inspect({Enum.sum([5, -2, 7]), Enum.sum([])})
    IO.inspect({Enum.count([5, -2, 7]), Enum.count([])})
    IO.inspect({Enum.to_list([5, -2, 7]), Enum.to_list([])})
  end
end
