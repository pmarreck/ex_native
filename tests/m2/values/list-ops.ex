defmodule NativeListOps do
  def main do
    numbers = [5, 3, 9, 3, -7, 0, 9, 12, 5, -7]
    IO.puts(Enum.sum(numbers))
    IO.puts(Enum.sum([]))
    IO.puts(Enum.sum([9_223_372_036_854_775_807, 1, 1]))
    IO.puts(Enum.sum([-9_223_372_036_854_775_808, -5]))
    IO.puts(Enum.count(numbers))
    IO.puts(Enum.count([]))
    show(Enum.sort(numbers))
    show(Enum.sort([]))
    show(Enum.sort([9_223_372_036_854_775_807 + 5, 3, -9_223_372_036_854_775_808 - 5, 7]))
    show(Enum.uniq(numbers))
    show(Enum.uniq([]))
    show(Enum.uniq([9_223_372_036_854_775_807 + 5, 3, 9_223_372_036_854_775_807 + 5, 3]))
    show(Enum.to_list(numbers))
    show(Enum.to_list([]))
    words = ["pear", "apple", "fig", "apple", "banana", "fig", ""]
    IO.puts(Enum.join(Enum.sort(words), ","))
    IO.puts(Enum.join(Enum.uniq(words), ","))
    atoms = [:pear, :apple, :fig, :apple, :zebra, :Banana, :fig]
    IO.puts(Enum.join(Enum.map(Enum.sort(atoms), &Atom.to_string/1), ","))
    IO.puts(Enum.join(Enum.map(Enum.uniq(atoms), &Atom.to_string/1), ","))
    IO.puts(checksum(200, 0))
  end

  defp show(list), do: IO.puts(Enum.join(Enum.map(list, &Integer.to_string/1), " "))

  defp checksum(0, sum), do: sum

  defp checksum(n, sum) do
    list = Enum.map(1..50, &rem(&1 * n * 7919, 101))
    sorted = Enum.sort(list)
    unique = Enum.uniq(list)
    checksum(n - 1, sum + Enum.sum(sorted) + Enum.count(unique) * 3 + hd(sorted) + hd(Enum.reverse(sorted)))
  end
end
