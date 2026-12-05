[properties, output] = System.argv()

defmodule HangulBoundaryCorpus do
  @hangul ~w(L V T LV LVT)
  @joins %{
    "L" => ~w(L V LV LVT),
    "V" => ~w(V T),
    "LV" => ~w(V T),
    "T" => ~w(T),
    "LVT" => ~w(T),
    "Other" => []
  }

  def write(properties, output) do
    {16, 0} = :unicode_util.spec_version()
    "# GraphemeBreakProperty-16.0.0.txt\n" <> _ = File.read!(properties)
    ranges = read_ranges(properties)

    all_points = for {class, range} <- ranges, point <- range, do: {point, class}
    classes = Map.new(all_points)
    true = map_size(classes) == length(all_points)

    hangul = Enum.filter(all_points, fn {_, class} -> class in @hangul end)
    representatives = Enum.map(@hangul, fn class -> List.keyfind!(hangul, class, 1) end)
    other = {?a, "Other"}
    false = Map.has_key?(classes, ?a)

    neighbors =
      for {class, first..last//1} <- ranges,
          class in @hangul,
          point <- [first - 1, last + 1],
          not Map.has_key?(classes, point),
          uniq: true,
          do: {point, "Other"}

    true = neighbors != []
    samples = representatives ++ [other]

    pairs =
      for point <- hangul ++ neighbors, sample <- samples, reduce: [] do
        pairs -> [{point, sample}, {sample, point} | pairs]
      end

    cases = pairs |> Enum.uniq() |> Enum.reverse() |> Enum.map(&encode/1)
    File.write!(Path.join(output, "inputs"), Enum.map(cases, fn {input, _} -> [input, "\n"] end))

    File.write!(
      Path.join(output, "expected.tsv"),
      Enum.map(cases, fn {input, spelling} ->
        [input, "\t", spelling, "\n"]
      end)
    )

    for class <- @hangul do
      count = Enum.count(hangul, fn {_, member} -> member == class end)
      IO.puts("#{class}\t#{count}")
    end

    IO.puts("other_neighbors\t#{length(neighbors)}")
    IO.puts("total\t#{length(cases)}")
  end

  defp read_ranges(properties) do
    for line <- File.stream!(properties),
        data = line |> String.split("#", parts: 2) |> hd() |> String.trim(),
        data != "" do
      [raw, class] = String.split(data, ";") |> Enum.map(&String.trim/1)
      {class, codepoints(raw)}
    end
  end

  defp codepoints(raw) do
    case String.split(raw, "..", parts: 2) |> Enum.map(&String.to_integer(&1, 16)) do
      [point] -> point..point
      [first, last] when first <= last -> first..last
    end
  end

  # UAX #29, GB6–GB8. Unjoined pairs in this corpus fall under GB999.
  defp encode({{left, left_class}, {right, right_class}}) do
    first = Base.encode16(<<left::utf8>>)
    second = Base.encode16(<<right::utf8>>)
    input = first <> second

    if right_class in Map.fetch!(@joins, left_class) do
      {input, input}
    else
      {input, first <> "," <> second}
    end
  end
end

HangulBoundaryCorpus.write(properties, output)
