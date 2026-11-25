defmodule NativeForSyntax do
  def main do
    # A list generator:
    IO.inspect(for n <- [1, 2, 3, 4], do: n * 2)

    # A comprehension with two generators
    IO.inspect(for x <- [1, 2], y <- [2, 3], do: x * y)

    # A comprehension with a generator and a filter
    IO.inspect(for n <- [1, 2, 3, 4, 5, 6], rem(n, 2) == 0, do: n)

    # Filter using `when`.
    users = [user: "john", admin: "meg", guest: "barbara"]
    names = for {type, name} when type != :guest <- users, do: String.upcase(name)
    IO.inspect(names)

    # Parse a binary stream/bitstring.
    pixels = <<213, 45, 132, 64, 76, 32, 76, 0, 0, 234, 32, 15>>
    IO.inspect(for <<r::8, g::8, b::8 <- pixels>>, do: {r, g, b})

    # Remove all spaces from a string.
    IO.inspect(for <<c <- " hello world ">>, c != ?\s, into: "", do: <<c>>)
  end
end
