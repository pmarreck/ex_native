defmodule UnicodeCaseContextOracle do
  def run(properties_file, unicode_data_file, output) do
    properties = casing_properties(properties_file)
    combining_classes = combining_classes(unicode_data_file)
    greek_seeds = [?A, ?Α, ?Σ, ?0, 0x0345, 0x0301, 0x200D, 0x0027]
    turkic_seeds = [?A, 0x0323, 0x0327, 0x0301, 0x034F, 0x0345]
    classifications = Enum.map(greek_seeds, &classification(&1, properties))
    true = MapSet.size(MapSet.new(classifications)) == 4
    true = MapSet.new(Enum.map(turkic_seeds, &Map.fetch!(combining_classes, &1))) ==
      MapSet.new([0, 202, 220, 230, 240])

    greek =
      for left <- contexts(greek_seeds), right <- contexts(greek_seeds) do
        points = left ++ [?Σ | right]
        input = List.to_string(points)
        expected = greek_lowercase([], points, properties)
        ^expected = String.downcase(input, :greek)
        input
      end

    turkic =
      for intervening <- contexts(turkic_seeds) do
        input = List.to_string([?I | intervening] ++ [0x0307])
        intervening_lowercase = intervening |> List.to_string() |> String.downcase()
        before_dot? = Enum.all?(intervening, &(Map.fetch!(combining_classes, &1) not in [0, 230]))

        spec =
          if before_dot?, do: "i" <> intervening_lowercase, else: "ı" <> intervening_lowercase <> <<0x0307::utf8>>

        {input, spec, String.downcase(input, :turkic)}
      end

    inputs = Enum.uniq(greek ++ Enum.map(turkic, &elem(&1, 0)))
    differences = Enum.reject(turkic, fn {_, spec, beam} -> spec == beam end)

    File.write!(Path.join(output, "inputs"), Enum.map(inputs, &[&1, "\n"]))

    File.write!(Path.join(output, "beam.out"), Enum.map(inputs, fn input ->
      [String.downcase(input, :greek), "\t", String.downcase(input, :turkic), "\n"]
    end))

    File.write!(Path.join(output, "spec-differences.tsv"), Enum.map(differences, fn {input, spec, beam} ->
      [Base.encode16(input), "\t", Base.encode16(spec), "\t", Base.encode16(beam), "\n"]
    end))

    IO.puts("Unicode Final_Sigma agrees with pinned BEAM in #{length(greek)} contexts")
    IO.puts("Unicode Turkic rules differ from pinned BEAM in #{length(differences)} of #{length(turkic)} contexts")
  end

  defp contexts(points), do: [[] | Enum.map(points, &[&1])] ++ for(a <- points, b <- points, do: [a, b])

  defp greek_lowercase(_, [], _), do: ""

  defp greek_lowercase(left, [point | right], properties) do
    lowered =
      case point do
        ?Σ ->
          if cased_context?(left, properties) and not cased_context?(right, properties),
            do: "ς",
            else: "σ"

        _ ->
          String.downcase(<<point::utf8>>)
      end

    lowered <> greek_lowercase([point | left], right, properties)
  end

  # Unicode 17.0 Table 3-17 specifies possessive matching. A character
  # with both properties is consumed as case-ignorable before testing Cased.
  defp cased_context?(points, properties) do
    points
    |> Enum.drop_while(fn point -> elem(classification(point, properties), 1) end)
    |> case do
      [point | _] -> elem(classification(point, properties), 0)
      [] -> false
    end
  end

  defp classification(point, properties),
    do: {MapSet.member?(properties["Cased"], point), MapSet.member?(properties["Case_Ignorable"], point)}

  defp casing_properties(path) do
    true = String.starts_with?(File.read!(path), "# DerivedCoreProperties-17.0.0.txt")

    path
    |> File.stream!()
    |> Enum.reduce(%{"Cased" => MapSet.new(), "Case_Ignorable" => MapSet.new()}, fn line, properties ->
      case line |> String.split("#", parts: 2) |> hd() |> String.split(";") |> Enum.map(&String.trim/1) do
        [interval, property] when property in ["Cased", "Case_Ignorable"] ->
          [first | last] = interval |> String.split("..") |> Enum.map(&String.to_integer(&1, 16))
          Enum.reduce(first..(List.first(last) || first), properties, fn point, acc ->
            Map.update!(acc, property, &MapSet.put(&1, point))
          end)

        _ ->
          properties
      end
    end)
  end

  defp combining_classes(path) do
    path
    |> File.stream!()
    |> Map.new(fn row ->
      [point, _, _, class | _] = String.split(row, ";")
      {String.to_integer(point, 16), String.to_integer(class)}
    end)
  end
end

[properties, unicode_data, output] = System.argv()
UnicodeCaseContextOracle.run(properties, unicode_data, output)
