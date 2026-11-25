defmodule MathLibc do
  def main([]) do
    :stdio
    |> IO.stream(:line)
    |> Stream.map(&(&1 |> String.trim_trailing("\n") |> String.split("\t")))
    |> print_rows()
  end

  def main(arguments), do: arguments |> Enum.chunk_every(2) |> print_rows()

  defp print_rows(rows) do
    IO.puts("function\tinput\tinput_bits\tresult\tresult_bits")

    Enum.each(rows, fn [name, text] ->
      {input, ""} = Float.parse(text)
      result = evaluate(name, input)
      IO.puts([name, ?\t, text, ?\t, bits(input), ?\t, Float.to_string(result), ?\t, bits(result)])
    end)
  end

  defp evaluate("cos", x), do: :math.cos(x)
  defp evaluate("exp", x), do: :math.exp(x)
  defp evaluate("log", x), do: :math.log(x)
  defp evaluate("sin", x), do: :math.sin(x)

  defp bits(value), do: Base.encode16(<<value::float-64>>, case: :lower)
end

MathLibc.main(System.argv())
