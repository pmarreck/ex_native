defmodule RegionalIndicatorCorpus do
  def write(properties, output) do
    {16, 0} = :unicode_util.spec_version()
    "# GraphemeBreakProperty-16.0.0.txt\n" <> _ = File.read!(properties)

    points =
      for line <- File.stream!(properties),
          data = line |> String.split("#", parts: 2) |> hd() |> String.trim(),
          fields = String.split(data, ";") |> Enum.map(&String.trim/1),
          [range, "Regional_Indicator"] <- [fields],
          point <- codepoints(range),
          do: point

    26 = length(points)
    26 = MapSet.size(MapSet.new(points))

    triples = for a <- points, b <- points, c <- points, do: {"triple", [[a, b], [c]]}

    contexts =
      for a <- points, b <- points, {name, clusters} <- contexts(a, b), do: {name, clusters}

    longer_runs =
      for offset <- 0..25, size <- [4, 5, 16, 17] do
        clusters =
          points
          |> Stream.cycle()
          |> Stream.drop(offset)
          |> Enum.take(size)
          |> Enum.chunk_every(2)

        {"longer_run", clusters}
      end

    cases = triples ++ contexts ++ longer_runs

    rows =
      for {name, clusters} <- cases do
        parts = Enum.map(clusters, &encode/1)
        {name, Enum.join(parts), Enum.join(parts, ",")}
      end

    true = MapSet.size(MapSet.new(rows, &elem(&1, 1))) == length(rows)

    File.write!(
      Path.join(output, "inputs"),
      Enum.map(rows, fn {_, input, _} -> [input, "\n"] end)
    )

    File.write!(
      Path.join(output, "expected.tsv"),
      Enum.map(rows, fn {_, input, expected} -> [input, "\t", expected, "\n"] end)
    )

    for {name, count} <- cases |> Enum.frequencies_by(&elem(&1, 0)) |> Enum.sort() do
      IO.puts("#{name}\t#{count}")
    end

    IO.puts("total\t#{length(cases)}")
  end

  # GB12 and GB13 count only the contiguous run of regional indicators.
  # The interruption can belong to an adjacent cluster under GB3, GB9, or GB9b.
  defp contexts(a, b) do
    [
      {"ordinary_prefix", [[?a], [a, b]]},
      {"prepend_prefix", [[0x0600, a, b]]},
      {"crlf_reset", [[a], [?\r, ?\n], [a, b]]},
      {"ordinary_reset", [[a], [?a], [a, b]]},
      {"extend_reset", [[a, 0x0301], [a, b]]},
      {"zwj_reset", [[a, 0x200D], [a, b]]}
    ]
  end

  defp codepoints(raw) do
    case String.split(raw, "..", parts: 2) |> Enum.map(&String.to_integer(&1, 16)) do
      [point] -> point..point
      [first, last] when first <= last -> first..last
    end
  end

  defp encode(points) do
    for(point <- points, into: <<>>, do: <<point::utf8>>) |> Base.encode16()
  end
end

[properties, output] = System.argv()
RegionalIndicatorCorpus.write(properties, output)
