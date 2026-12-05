defmodule UnicodeNormalizationOrderingCorpus do
  # U+034F has combining class zero and prevents reordering across it.
  @joiner 0x034F

  def run(unicode_data, existing, output) do
    {marks, classes} = combining_marks(unicode_data)
    witnesses = marks |> Enum.uniq_by(&elem(&1, 1)) |> Enum.sort_by(&elem(&1, 1))
    ^classes = MapSet.new(witnesses, &elem(&1, 1))

    # Two nonstarters with no decomposition can change only by canonical ordering.
    pairs =
      for mark <- marks,
          witness <- witnesses,
          {left, right} <- [{mark, witness}, {witness, mark}] do
        {left_point, left_class} = left
        {right_point, right_class} = right
        input = chars([left_point, right_point])
        expected = if left_class > right_class, do: chars([right_point, left_point]), else: input
        {input, expected}
      end

    resets =
      for {high, high_class} <- witnesses,
          {low, low_class} <- witnesses,
          high_class > low_class do
        {chars([high, @joiner, low, high, low]), chars([high, @joiner, low, low, high])}
      end

    published =
      existing
      |> File.stream!()
      |> MapSet.new(fn line ->
        line |> String.split("\t", parts: 2) |> hd() |> Base.decode16!(case: :lower)
      end)

    cases =
      (pairs ++ resets)
      |> Enum.uniq()
      |> Enum.reject(fn {input, _} -> MapSet.member?(published, input) end)
      |> Enum.sort()

    File.open!(output, [:write], fn file ->
      for {input, expected} <- cases do
        normalized = Base.encode16(expected, case: :lower)

        IO.puts(
          file,
          Enum.join([Base.encode16(input, case: :lower) | List.duplicate(normalized, 4)], "\t")
        )
      end
    end)

    IO.puts("#{length(marks)} combining marks across #{MapSet.size(classes)} nonzero classes")
    IO.puts("#{length(cases)} new normalization inputs")
  end

  defp combining_marks(unicode_data) do
    marks =
      for line <- File.stream!(unicode_data),
          [point, _, _, class, _, mapping | _] = String.split(line, ";"),
          class != "0" do
        {String.to_integer(point, 16), String.to_integer(class), mapping}
      end

    undecomposed = for {point, class, ""} <- marks, do: {point, class}
    {undecomposed, MapSet.new(marks, &elem(&1, 1))}
  end

  defp chars(points), do: for(point <- points, into: <<>>, do: <<point::utf8>>)
end

[unicode_data, existing, output] = System.argv()
UnicodeNormalizationOrderingCorpus.run(unicode_data, existing, output)
