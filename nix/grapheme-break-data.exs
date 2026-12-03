[ucd, output] = System.argv()

defmodule GraphemeBreakData do
  def write(ucd, output) do
    classes =
      ranges(ucd, "GraphemeBreakProperty.txt", fn
        "LV" -> nil
        "LVT" -> nil
        "Regional_Indicator" -> "Regional"
        "SpacingMark" -> "SpacingMark"
        "ZWJ" -> "Joiner"
        "CR" -> "CarriageReturn"
        "LF" -> "Control"
        class -> class
      end)

    pictographs =
      ranges(ucd, "emoji-data.txt", fn
        "Extended_Pictographic" -> true
        _ -> nil
      end)

    indic =
      ranges(ucd, "IndicSyllabicCategory.txt", fn
        "Consonant" -> "Consonant"
        "Virama" -> "Linker"
        _ -> nil
      end)

    File.write!(output, [
      table("BREAK_CLASSES", "(u32, u32, BreakClass)", classes, &", BreakClass::#{&1}"),
      table("PICTOGRAPHS", "(u32, u32)", pictographs, fn true -> "" end),
      table("INDIC_CLASSES", "(u32, u32, IndicClass)", indic, &", IndicClass::#{&1}")
    ])
  end

  defp ranges(ucd, name, property) do
    for line <- File.stream!(Path.join(ucd, name)),
        data = line |> String.split("#", parts: 2) |> hd() |> String.trim(),
        data != "",
        [raw, value] = String.split(data, ";"),
        class = property.(String.trim(value)),
        class != nil do
      case String.split(String.trim(raw), "..", parts: 2) do
        [point] -> {hex(point), hex(point), class}
        [first, last] -> {hex(first), hex(last), class}
      end
    end
  end

  defp table(name, type, ranges, format) do
    sorted = Enum.sort(ranges)

    Enum.reduce(sorted, -1, fn {first, last, _}, finish ->
      true = first > finish and last >= first
      last
    end)

    [
      "static #{name}: &[#{type}] = &[\n",
      Enum.map(sorted, fn {first, last, class} ->
        "    (#{first}, #{last}#{format.(class)}),\n"
      end),
      "];\n"
    ]
  end

  defp hex(point), do: String.to_integer(point, 16)
end

GraphemeBreakData.write(ucd, output)
