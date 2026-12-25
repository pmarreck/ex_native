defmodule NativeBinaryGenerators do
  @packet <<1::1, 5::3, 0::1, 2::3, 1::1, 7::3, 1::2>>

  def main do
    value = List.first(System.argv(), "A0B1C0z")
    chars = for <<letter, ?0 <- value>>, do: letter
    IO.puts(chars === [65, 67])
    fields = for <<1::1, field::3 <- @packet>>, field > 5, do: field
    IO.puts(fields === [7])

    nested = for prefix <- [1, 2], <<letter <- "AB">>, do: {prefix, letter}
    IO.puts(nested === [{1, 65}, {1, 66}, {2, 65}, {2, 66}])

    unpaired = for <<left, right <- "abc">>, do: {left, right}
    IO.puts(unpaired === [{97, 98}])

    # These only compare the length of a piece, and read nothing from it.
    unread = {for(<<_::8 <- "abc">>, do: 1), for(<<_::10 <- "abc">>, do: 1)}
    IO.puts(unread === {[1, 1, 1], [1, 1]})
  end
end
