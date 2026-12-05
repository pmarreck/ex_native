[derived, otp_ucd, output] = System.argv()

defmodule GraphemeRuleCorpus do
  defp rows(file) do
    file
    |> File.stream!()
    |> Stream.map(fn line -> line |> String.split("#", parts: 2) |> hd() |> String.trim() end)
    |> Stream.reject(&(&1 == ""))
    |> Stream.map(fn row -> String.split(row, ";") |> Enum.map(&String.trim/1) end)
  end

  defp scalars(range) do
    case String.split(range, "..", parts: 2) |> Enum.map(&String.to_integer(&1, 16)) do
      [point] -> [point]
      [first, last] when first <= last -> first..last
    end
  end

  defp classes(file, classify) do
    file
    |> rows()
    |> Enum.flat_map(fn [range | fields] ->
      case classify.(fields) do
        nil -> []
        role -> Enum.map(scalars(range), &{role, &1})
      end
    end)
    |> Enum.group_by(&elem(&1, 0), &elem(&1, 1))
  end

  defp encode(points) do
    points
    |> Enum.map(fn point -> <<point::utf8>> end)
    |> IO.iodata_to_binary()
    |> Base.encode16()
  end

  defp spell(clusters), do: Enum.map_join(clusters, ",", &encode/1)

  defp each_scalar(role, points, clusters) do
    true = points != [] and length(points) == MapSet.size(MapSet.new(points))

    Enum.map(points, fn point ->
      {specification, compatibility} = clusters.(point)
      {role, specification, compatibility}
    end)
  end

  defp join_each(role, points, context) do
    each_scalar(role, points, fn point ->
      joined = [context.(point)]
      {joined, joined}
    end)
  end

  def write(derived, otp_ucd, output) do
    {16, 0} = :unicode_util.spec_version()
    "# DerivedCoreProperties-16.0.0.txt\n" <> _ = File.read!(derived)

    indic = classes(derived, fn
      ["InCB", role] -> role
      [_] -> nil
    end)

    %{"Consonant" => consonants, "Linker" => linkers, "Extend" => extenders} = indic
    3 = map_size(indic)

    %{"Extend" => grapheme_extenders, "SpacingMark" => spacing_marks} =
      classes(Path.join(otp_ucd, "GraphemeBreakProperty.txt"), fn
        ["Extend"] -> "Extend"
        ["SpacingMark"] -> "SpacingMark"
        [_] -> nil
      end)

    %{"Extended_Pictographic" => pictographs} =
      classes(Path.join(otp_ucd, "emoji-data.txt"), fn
        ["Extended_Pictographic"] -> "Extended_Pictographic"
        [_] -> nil
      end)

    ka = 0x0915
    virama = 0x094D
    zwj = 0x200D
    face = 0x1F600

    cases =
      join_each("gb9c_consonant_l", consonants, &[&1, virama, ka]) ++
      join_each("gb9c_consonant_r", consonants, &[ka, virama, &1]) ++
      join_each("gb9c_linker", linkers, &[ka, &1, ka]) ++
      join_each("gb9c_extend_l", extenders, &[ka, &1, virama, ka]) ++
      join_each("gb9c_extend_r", extenders, &[ka, virama, &1, ka]) ++
      join_each("gb11_pictograph_l", pictographs, &[&1, zwj, face]) ++
      join_each("gb11_pictograph_r", pictographs, &[face, zwj, &1]) ++
      join_each("gb11_extend", grapheme_extenders, &[face, &1, zwj, face]) ++
      # Each pair records the boundaries from UAX #29 and the pinned OTP profile.
      each_scalar("gb11_spacing_mark", spacing_marks, fn mark ->
        {[[face, mark, zwj], [face]], [[face, mark, zwj, face]]}
      end) ++
      each_scalar("gb9_after_zwj", grapheme_extenders, fn extender ->
        {[[face, zwj, extender], [face]], [[face, zwj], [extender], [face]]}
      end) ++
      [
        {"gb9c_missing_linker", [[ka, zwj], [ka]], [[ka, zwj], [ka]]},
        {"gb9c_zwnj", [[ka, virama, 0x200C], [ka]], [[ka, virama, 0x200C, ka]]},
        {"gb9c_spacing_mark", [[ka, 0x093E, virama], [ka]], [[ka, 0x093E, virama, ka]]},
        {"gb9c_tamil", [[0x0B95, 0x0BCD], [0x0B95]], [[0x0B95, 0x0BCD, 0x0B95]]},
        {"gb11_missing_zwj", [[face, 0x0301], [face]], [[face, 0x0301], [face]]}
      ]

    results =
      for {role, specification, compatibility} <- cases do
        input = encode(List.flatten(specification))
        ^input = encode(List.flatten(compatibility))
        {role, input, spell(specification), spell(compatibility)}
      end

    File.write!(Path.join(output, "inputs"), Enum.map(results, &[elem(&1, 1), "\n"]))

    File.write!(Path.join(output, "expected.tsv"), Enum.map(results, fn {_, input, _, pinned} ->
      [input, "\t", pinned, "\n"]
    end))

    File.write!(Path.join(output, "spec-differences.tsv"), for(
      {role, input, spec, pinned} <- results,
      spec != pinned,
      do: [role, "\t", input, "\t", spec, "\t", pinned, "\n"]
    ))

    for {role, count} <- results |> Enum.frequencies_by(&elem(&1, 0)) |> Enum.sort() do
      IO.puts("#{role}\t#{count}")
    end

    IO.puts("total\t#{length(results)}")
  end
end

GraphemeRuleCorpus.write(derived, otp_ucd, output)
