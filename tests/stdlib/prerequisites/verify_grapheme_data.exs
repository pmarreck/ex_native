[corpus] = System.argv()

File.stream!(corpus)
|> Stream.map(fn line -> line |> String.split("#", parts: 2) |> hd() |> String.trim() end)
|> Stream.reject(&(&1 == ""))
|> Enum.each(fn case_data ->
  parts =
    for cluster <- String.split(case_data, "÷", trim: true),
        cluster = String.trim(cluster),
        cluster != "" do
      for hex <- String.split(cluster), hex != "×", do: String.to_integer(hex, 16)
    end

  case :unicode.characters_to_binary(parts) do
    bytes when is_binary(bytes) ->
      Enum.reduce(parts, bytes, fn expected, input ->
        [head | remainder] = :unicode_util.gc(input)
        ^expected = List.wrap(head)
        IO.puts(:binary.encode_hex(input))
        remainder
      end)

    {:error, _, [surrogate | _]} when surrogate in 0xD800..0xDFFF ->
      :ok
  end
end)
