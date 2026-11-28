# Calls for checking ExNative's Integer against Elixir's (differential.exs):
# small, large and negative integers, every valid base and invalid ones,
# strings with signs, letters of either case, separators and non-ASCII
# digits, digit lists with digits out of range, and malformed arguments.
defmodule StdlibCalls.Integer do
  @integers [0, 1, -1, 2, 7, -7, 10, -10, 255, -255, 36, 1000, 12_345, 2 ** 64, -(2 ** 64), 2 ** 100 + 3, 1.0, :a]
  @bases [2, 3, 8, 10, 16, 35, 36, 1, 0, -2, 37, 1.0, :a]
  @strings ["", "0", "-0", "12abc", "-12", "+12", "+", "-", "+-1", " 12", "1_000", "ff", "FFz", "zz", "ZZ", "Zz9",
            "0x1F", "12.5", <<255, ?1>>, "١٢", "9" <> String.duplicate("9", 40), "-" <> String.duplicate("7", 30)]
  @digit_lists [[], [0], [1, 2, 3], [1, 15], [1, 16], [-1, 2], [1, -2], [-9], [-10], [-36], [3, -16], [35], [36], [0, 0, 1], [1 | 2], [1.0], :x]

  def calls do
    unary =
      for integer <- @integers, name <- [:digits, :popcount, :to_string, :to_charlist, :to_char_list],
          do: {name, [integer]}

    with_base =
      for integer <- @integers, base <- @bases, name <- [:digits, :to_string, :to_charlist, :to_char_list],
          do: {name, [integer, base]}

    binary =
      for a <- @integers, b <- @integers, name <- [:mod, :floor_div, :ceil_div, :gcd, :extended_gcd, :pow],
          not (name == :pow and is_integer(b) and b > 4096),
          do: {name, [a, b]}

    parsing = for(string <- @strings, do: {:parse, [string]}) ++ for(string <- @strings, base <- @bases, do: {:parse, [string, base]})

    undigits =
      for(digits <- @digit_lists, do: {:undigits, [digits]}) ++
        for(digits <- @digit_lists, base <- @bases, do: {:undigits, [digits, base]})

    odd = [{:parse, [:atom]}, {:parse, [~c"12"]}, {:parse, [:atom, 10]}, {:pow, [2, 300]}, {:pow, [-3, 151]}]
    unary ++ with_base ++ binary ++ parsing ++ undigits ++ odd
  end
end
