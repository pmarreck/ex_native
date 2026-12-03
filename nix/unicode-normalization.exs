[ucd, output] = System.argv()

defmodule NormalizationData do
  def write(ucd, output) do
    {classes, canonical, compatible} =
      ucd
      |> Path.join("UnicodeData.txt")
      |> File.stream!()
      |> Enum.reduce({%{}, %{}, %{}}, &read_codepoint/2)

    exclusions =
      ucd
      |> Path.join("CompositionExclusions.txt")
      |> File.stream!()
      |> Stream.map(fn line -> line |> String.split("#", parts: 2) |> hd() |> String.trim() end)
      |> Stream.reject(&(&1 == ""))
      |> Enum.map(&hex/1)
      |> MapSet.new()

    compositions =
      for {result, [first, second]} <- canonical,
          not Map.has_key?(classes, first),
          not Map.has_key?(classes, result),
          not MapSet.member?(exclusions, result),
          do: {{first, second}, result}

    true = length(compositions) == map_size(Map.new(compositions))

    File.write!(output, [
      table("COMBINING_CLASS", "(char, u8)", classes, fn {point, class} ->
        [char(point), ", ", Integer.to_string(class)]
      end),
      mapping_table("CANONICAL_DECOMPOSITION", canonical),
      mapping_table("COMPATIBILITY_DECOMPOSITION", Map.merge(canonical, compatible)),
      table("CANONICAL_COMPOSITION", "((char, char), char)", compositions, fn {{first, second}, result} ->
        ["(", char(first), ", ", char(second), "), ", char(result)]
      end),
      range_table("EXTENDED_PICTOGRAPHS", ucd, "emoji-data.txt", ["Extended_Pictographic"]),
      range_table("GRAPHEME_EXTENSIONS", ucd, "GraphemeBreakProperty.txt", ["Extend", "SpacingMark"])
    ])
  end

  defp read_codepoint(line, {classes, canonical, compatible}) do
    [hex, _, _, class, _, mapping | _] = String.split(line, ";")
    point = hex(hex)
    classes = if class == "0", do: classes, else: Map.put(classes, point, String.to_integer(class))

    case String.split(mapping) do
      [] -> {classes, canonical, compatible}
      ["<" <> _ | codes] -> {classes, canonical, Map.put(compatible, point, Enum.map(codes, &hex/1))}
      codes -> {classes, Map.put(canonical, point, Enum.map(codes, &hex/1)), compatible}
    end
  end

  defp mapping_table(name, mappings) do
    table(name, "(char, &[char])", mappings, fn {point, codes} ->
      expanded = Enum.flat_map(codes, &decompose(&1, mappings))
      [char(point), ", &[", Enum.map_intersperse(expanded, ", ", &char/1), "]"]
    end)
  end

  defp decompose(point, mappings) do
    case Map.fetch(mappings, point) do
      {:ok, codes} -> Enum.flat_map(codes, &decompose(&1, mappings))
      :error -> [point]
    end
  end

  defp table(name, type, entries, format) do
    ["static ", name, ": &[", type, "] = &[\n",
     Enum.map(Enum.sort(entries), fn entry -> ["    (", format.(entry), "),\n"] end),
     "];\n"]
  end

  defp range_table(name, ucd, file, properties) do
    ranges =
      for line <- File.stream!(Path.join(ucd, file)),
          text = line |> String.split("#", parts: 2) |> hd() |> String.trim(),
          text != "",
          [raw_range, property] = String.split(text, ";"),
          String.trim(property) in properties do
        case String.split(String.trim(raw_range), "..", parts: 2) do
          [point] -> {hex(point), hex(point)}
          [first, last] -> {hex(first), hex(last)}
        end
      end

    table(name, "(u32, u32)", ranges, fn {first, last} ->
      [Integer.to_string(first), ", ", Integer.to_string(last)]
    end)
  end

  defp hex(code), do: String.to_integer(code, 16)
  defp char(point), do: ["'\\u{", Integer.to_string(point, 16), "}'"]
end

NormalizationData.write(ucd, output)
