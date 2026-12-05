defmodule GraphemePrecedenceCorpus do
  @controls ~w(CR LF Control)
  @swept_classes @controls ++ ~w(Prepend SpacingMark)
  @pair_joins %{
    "L" => ~w(L V LV LVT),
    "LV" => ~w(V T),
    "V" => ~w(V T),
    "LVT" => ~w(T),
    "T" => ~w(T),
    "Regional_Indicator" => ~w(Regional_Indicator)
  }
  @classes ~w(CR LF Control Extend ZWJ Prepend SpacingMark L V T LV LVT Regional_Indicator Other)

  def write(properties, output) do
    {16, 0} = :unicode_util.spec_version()
    "# GraphemeBreakProperty-16.0.0.txt\n" <> _ = source = File.read!(properties)
    true = source =~ "# @missing: 0000..10FFFF; Other\n"

    ranges = read_ranges(source)
    assignments = for {class, range} <- ranges, point <- range, do: {point, class}
    classes = Map.new(assignments)
    true = length(assignments) == map_size(classes)
    by_class = Enum.group_by(assignments, &elem(&1, 1), &elem(&1, 0))
    true = Enum.sort(Map.keys(by_class)) == Enum.sort(@classes -- ["Other"])
    false = Map.has_key?(classes, ?a)

    witnesses = [?a | Enum.map(@classes -- ["Other"], &Enum.min(Map.fetch!(by_class, &1)))]
    swept = Enum.flat_map(@swept_classes, &Map.fetch!(by_class, &1))

    neighbors =
      for {class, first..last//1} <- ranges,
          class in @swept_classes,
          point <- [first - 1, last + 1],
          point in 0..0x10FFFF and point not in 0xD800..0xDFFF,
          point not in swept,
          uniq: true,
          do: point

    pairs =
      for point <- swept ++ neighbors, witness <- witnesses, reduce: MapSet.new() do
        pairs -> pairs |> MapSet.put({point, witness}) |> MapSet.put({witness, point})
      end

    rows =
      for {left, right} <- Enum.sort(pairs) do
        first = Base.encode16(<<left::utf8>>)
        second = Base.encode16(<<right::utf8>>)
        left_class = Map.get(classes, left, "Other")
        right_class = Map.get(classes, right, "Other")

        value =
          if joins?(left_class, right_class), do: first <> second, else: first <> "," <> second

        {first <> second, value}
      end

    File.write!(Path.join(output, "inputs"), Enum.map(rows, fn {input, _} -> [input, "\n"] end))

    File.write!(
      Path.join(output, "expected.tsv"),
      Enum.map(rows, fn {input, value} -> [input, "\t", value, "\n"] end)
    )

    for class <- @swept_classes, do: IO.puts("#{class}\t#{length(Map.fetch!(by_class, class))}")
    IO.puts("range_neighbors\t#{length(neighbors)}")
    IO.puts("witness_classes\t#{length(witnesses)}")
    IO.puts("total\t#{length(rows)}")
  end

  defp read_ranges(source) do
    for line <- String.split(source, "\n"),
        row = line |> String.split("#", parts: 2) |> hd() |> String.trim(),
        row != "" do
      [raw, class] = String.split(row, ";") |> Enum.map(&String.trim/1)

      case String.split(raw, "..", parts: 2) |> Enum.map(&String.to_integer(&1, 16)) do
        [point] -> {class, point..point}
        [first, last] when first <= last -> {class, first..last}
      end
    end
  end

  # UAX #29 orders GB3 before GB4/GB5 and both before the joining rules.
  # For two scalars, GB9c and GB11 have too little context, and GB12 joins an RI pair.
  defp joins?("CR", "LF"), do: true
  defp joins?(left, right) when left in @controls or right in @controls, do: false
  defp joins?("Prepend", _right), do: true
  defp joins?(_left, right) when right in ~w(Extend ZWJ SpacingMark), do: true
  defp joins?(left, right), do: right in Map.get(@pair_joins, left, [])
end

[properties, output] = System.argv()
GraphemePrecedenceCorpus.write(properties, output)
