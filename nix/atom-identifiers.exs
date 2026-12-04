defmodule AtomIdentifierData do
  import Bitwise

  def write(ucd, output) do
    aliases =
      for ["sc", short, long | _] <- rows(ucd, "PropertyValueAliases.txt"), into: %{} do
        {short, long}
      end

    # UTS #39 resolves a few East Asian script combinations as one writing system.
    writing_systems = %{
      "Han" => ["Chinese", "Japanese", "Korean"],
      "Bopomofo" => ["Chinese"],
      "Hiragana" => ["Japanese"],
      "Katakana" => ["Japanese"],
      "Hangul" => ["Korean"]
    }

    categories = identifier_categories(ucd)
    scripts = script_memberships(ucd, aliases, writing_systems, categories)

    masks =
      scripts
      |> Map.values()
      |> Enum.reduce(MapSet.new(["Latin"]), &MapSet.union/2)
      |> Enum.sort()
      |> Enum.with_index(fn name, index -> {name, 1 <<< index} end)
      |> Map.new()

    true = map_size(masks) <= 128

    all = (1 <<< map_size(masks)) - 1

    ranges =
      categories
      |> Enum.sort()
      |> Enum.reduce([], fn {point, category}, ranges ->
        # Elixir allows Greek mu in any script because the micro sign is Common.
        mask =
          case scripts[point] do
            names when not is_nil(names) and point != 0x03BC ->
              Enum.reduce(names, 0, fn name, mask -> mask ||| Map.fetch!(masks, name) end)

            _ ->
              all
          end

        case ranges do
          [{first, last, ^category, ^mask} | rest] when last + 1 == point ->
            [{first, point, category, mask} | rest]

          _ ->
            [{point, point, category, mask} | ranges]
        end
      end)
      |> Enum.reverse()

    File.write!(output, [
      "const ALL_SCRIPTS: u128 = #{all};\n",
      "const LATIN: u128 = #{masks["Latin"]};\n",
      "static IDENTIFIER_RANGES: &[(u32, u32, Letter, u128)] = &[\n",
      for {first, last, category, mask} <- ranges do
        "    (#{first}, #{last}, Letter::#{category}, #{mask}),\n"
      end,
      "];\n"
    ])
  end

  defp identifier_categories(ucd) do
    {categories, nil} =
      Enum.reduce(rows(ucd, "UnicodeData.txt"), {%{}, nil}, fn [hex, name, general | _],
                                                               {map, first} ->
        point = hex(hex)

        cond do
          String.ends_with?(name, ", First>") -> {map, point}
          is_integer(first) -> {include_category(map, first..point, general), nil}
          true -> {include_category(map, point..point, general), nil}
        end
      end)

    categories =
      Enum.reduce(rows(ucd, "PropList.txt"), categories, fn [range, property], map ->
        case property do
          "Other_ID_Start" ->
            Enum.reduce(points(range), map, fn point, acc ->
              Map.update(acc, point, "Start", &if(&1 == "Upper", do: &1, else: "Start"))
            end)

          "Other_ID_Continue" ->
            insert_category(map, points(range), "Continue")

          _ ->
            map
        end
      end)

    excluded =
      for [range, property] <- rows(ucd, "PropList.txt"),
          property in ["Pattern_Syntax", "Pattern_White_Space"],
          point <- points(range),
          into: MapSet.new(),
          do: point

    allowed =
      for [range, types] <- rows(ucd, "IdentifierType.txt"),
          Enum.any?(String.split(types), &(&1 in ["Recommended", "Inclusion"])),
          point <- points(range),
          into: MapSet.new(),
          do: point

    Map.filter(categories, fn {point, _} ->
      point > 127 and point in allowed and point not in excluded
    end)
  end

  defp include_category(map, points, general) do
    cond do
      general in ~w(Lu Lt) -> insert_category(map, points, "Upper")
      general in ~w(Ll Lm Lo Nl) -> insert_category(map, points, "Start")
      general in ~w(Mn Mc Nd Pc) -> insert_category(map, points, "Continue")
      true -> map
    end
  end

  defp insert_category(map, points, category) do
    Enum.reduce(points, map, &Map.put_new(&2, &1, category))
  end

  defp script_memberships(ucd, aliases, writing_systems, categories) do
    for file <- ["Scripts.txt", "ScriptExtensions.txt"],
        [range, property] <- rows(ucd, file),
        names = Enum.map(String.split(property), &Map.get(aliases, &1, &1)),
        Enum.all?(names, &(&1 not in ["Common", "Inherited"])),
        expanded = MapSet.new(Enum.flat_map(names, &[&1 | Map.get(writing_systems, &1, [])])),
        point <- points(range),
        Map.has_key?(categories, point),
        reduce: %{} do
      map -> Map.update(map, point, expanded, &MapSet.union(&1, expanded))
    end
  end

  defp rows(ucd, file) do
    ucd
    |> Path.join(file)
    |> File.stream!()
    |> Stream.map(fn line -> line |> String.split("#", parts: 2) |> hd() |> String.trim() end)
    |> Stream.reject(&(&1 == ""))
    |> Stream.map(fn line -> line |> String.split(";") |> Enum.map(&String.trim/1) end)
  end

  defp points(range) do
    [first | rest] = range |> String.split("..") |> Enum.map(&hex/1)
    first..List.first(rest, first)
  end

  defp hex(code), do: String.to_integer(code, 16)
end

[ucd, output] = System.argv()
AtomIdentifierData.write(ucd, output)
