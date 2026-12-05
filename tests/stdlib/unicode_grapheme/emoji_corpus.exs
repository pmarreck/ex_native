[dataset, output] = System.argv()

lines = File.read!(dataset) |> String.split("\n")
true = "# Version: 16.0" in lines

rows =
  lines
  |> Enum.map(fn line -> line |> String.split("#", parts: 2) |> hd() |> String.trim() end)
  |> Enum.reject(&(&1 == ""))
  |> Enum.map(fn row ->
    [points, status] = String.split(row, ";")
    bytes = for hex <- String.split(points), into: <<>>, do: <<String.to_integer(hex, 16)::utf8>>
    {bytes, String.trim(status)}
  end)

# Totals from the pinned file's summary, with each listed spelling present once.
%{
  "fully-qualified" => 3781,
  "minimally-qualified" => 1009,
  "unqualified" => 243,
  "component" => 9
} = Enum.frequencies_by(rows, &elem(&1, 1))

inputs = Enum.map(rows, &elem(&1, 0))
true = length(inputs) == MapSet.size(MapSet.new(inputs))
File.write!(output, Enum.map(inputs, &[Base.encode16(&1), "\n"]))
IO.puts("#{length(inputs)} distinct Emoji 16.0 sequences and components")
