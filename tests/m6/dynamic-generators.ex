defmodule NativeDynamicGenerators do
  @records <<2, "AB", 0, 1, "C", 3, "D">>
  @tagged <<0, 2, "AB", 1, 1, "C", 0, 0, 1, 1, "D", 1, 3, "z">>
  @damaged <<"Aé", 255, "B">>
  @float_frames <<32, 0x7FC00000::32, 32, 0x3FC00000::32>>

  def main do
    records = for <<count, body::binary-size(count) <- @records>>, do: body
    IO.puts(records === ["AB", "", "C"])

    selected = for <<1, count, body::binary-size(count) <- @tagged>>, body !== "D", do: body
    IO.puts(selected === ["C"])

    scalars = for <<character::utf8 <- @damaged>>, do: character
    IO.puts(scalars === [?A, ?é])
    pure = for <<character::utf8 <- "Aé💡">>, do: character
    IO.puts(pure === [?A, ?é, ?💡])
    floats = for <<width, value::float-size(width) <- @float_frames>>, do: value
    IO.puts(floats === [1.5])
  end
end
