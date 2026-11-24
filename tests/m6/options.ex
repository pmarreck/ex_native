defmodule NativeCollectionOptions do
  def unique do
    values = for value <- [1, 1, 1.0, 0.0, -0.0, 0.0], uniq: true, do: observe(value)
    IO.puts(values === [1, 1.0, 0.0, -0.0])

    tuples = for item <- [2, 2, 3, 2], uniq: true, into: [], do: {:item, item}
    IO.puts(tuples === [{:item, 2}, {:item, 3}])

    nested = for left <- [4, 4, 9], uniq: true do
      for right <- [left, left], uniq: true, do: right
    end
    IO.puts(nested === [[4], [9]])

    <<1::1, slice::bitstring-size(3)>> = <<1::1, 5::3>>
    bits = for value <- [slice, <<5::3>>, <<6::3>>, <<5::4>>], uniq: true, do: value
    IO.puts(bits === [<<5::3>>, <<6::3>>, <<5::4>>])

    args = for _ <- [1, 2], uniq: true, do: System.argv()
    IO.puts(length(args))

    no_input = for _ <- [], uniq: true, do: observe(0)
    IO.puts(no_input === [])
    duplicates = for value <- [3, 3], uniq: false, do: value
    IO.puts(duplicates === [3, 3])
  end

  def into do
    binary = for word <- words(), into: binary_seed(), uniq: true, do: observe(word)
    IO.puts(binary)

    map = for entry <- [x: 1, x: 3, x: 3, y: 5], into: map_seed(), uniq: true, do: entry
    IO.puts(map === %{7 => 11, :old => 7, :x => 3, :y => 5})
    plain = for entry <- [w: 1, w: 2], into: %{}, do: entry
    IO.puts(plain === %{w: 2})

    empty = for word <- [], into: binary_seed(), do: observe(word)
    IO.puts(empty === "prefix ")
    list = for value <- [9], into: list_seed(), do: value
    IO.puts(list === [9])
  end

  def bits do
    <<1::1, unaligned::binary-size(1), piece::bitstring>> = <<1::1, 250, 5::3>>
    mixed = for bit <- [piece, <<2::3>>, unaligned, <<1::1>>, "Z"], into: <<1::1>>, do: bit
    IO.puts(mixed === <<1::1, 5::3, 2::3, 250, 1::1, "Z">>)
    IO.puts(is_binary(mixed))

    partial = for bit <- [piece, <<2::2>>, piece], into: <<1::1>>, uniq: true, do: bit
    IO.puts(partial === <<1::1, 5::3, 2::2>>)
    IO.puts(bit_size(partial))

    rounded = for bit <- [<<5::3>>, <<20::5>>], into: "", do: bit
    IO.puts(rounded === <<5::3, 20::5>>)
    byte_start = for bit <- ["match", <<1::1>>], into: "", do: bit
    IO.puts(byte_start === <<"match", 1::1>>)
  end

  defp words do
    IO.puts("words")
    ["B", "A", "B", "C"]
  end

  defp binary_seed do
    IO.puts("binary seed")
    "prefix "
  end

  defp map_seed do
    IO.puts("map seed")
    %{7 => 11, :old => 7}
  end

  defp list_seed do
    IO.puts("list seed")
    []
  end

  defp observe(value) do
    IO.puts("yielded")
    value
  end
end
