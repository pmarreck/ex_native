defmodule SnippetOracles do
  import Bitwise

  def main(["population" | extra]) do
    (Enum.to_list(0..255) ++ integers(extra))
    |> Enum.each(fn value -> IO.puts(population(value)) end)
  end

  def main(["population-sum", rounds]) do
    IO.puts(Enum.sum(for value <- 1..integer(rounds)//1, do: population(value)))
  end

  def main(["reverse-bytes" | words]) do
    for binary <- [<<0, 255, 128, 65>> | words] do
      IO.puts(byte_size(binary))
      binary |> :binary.bin_to_list() |> Enum.reverse() |> each_line()
    end
  end

  def main(["fib-pairs" | indexes]) do
    for index <- integers(indexes), value = fibonacci(index), do: each_line([value, value])
  end

  def main(["fib" | indexes]), do: indexes |> integers() |> Enum.map(&fibonacci/1) |> each_line()

  def main(["fib-prefixes" | counts]) do
    for count <- integers(counts) do
      IO.puts(Enum.map_join(1..count//1, ",", &fibonacci/1))
    end
  end

  def main(["factorial", number]), do: IO.puts(Enum.product(1..integer(number)//1))
  def main(["power", base, exponent]), do: IO.puts(Integer.pow(integer(base), integer(exponent)))
  def main(["largest-float-as-int"]), do: IO.puts(((1 <<< 53) - 1) <<< 971)

  def main([style, base, count]) when style in ["fraction", "fraction-lines"] do
    for index <- 1..integer(count)//1 do
      {numerator, denominator} = fraction(index, integer(base), 0, 1)

      case style do
        "fraction" -> IO.puts("#{numerator}/#{denominator}")
        "fraction-lines" -> each_line([numerator, denominator])
      end
    end
  end

  def main(["rle-input"]) do
    :rand.seed(:exsss, {2026, 0, 1})
    for _ <- 1..800, do: IO.puts(:rand.uniform(15) - 8)
  end

  def main(["decimals"]) do
    :rand.seed(:exsss, {37, 0, 1})

    for _ <- 1..256 do
      digits = for _ <- 1..:rand.uniform(109), into: "", do: <<?0 + :rand.uniform(10) - 1>>
      dot = :rand.uniform(byte_size(digits) + 1) - 1
      <<left::binary-size(^dot), right::binary>> = digits
      sign = Enum.at(["", "+", "-"], :rand.uniform(3) - 1)
      exponent = :rand.uniform(720) - 371
      tail = Enum.at(["", "e+", " note", ".next", "_"], :rand.uniform(5) - 1)
      IO.puts("#{sign}#{left}.#{right}e#{exponent}#{tail}")
    end
  end

  def main(["maze", path, width, height]) do
    width = integer(width)
    height = integer(height)
    rows = path |> File.read!() |> String.split("\n")
    {rows, [""]} = Enum.split(rows, -1)
    wall = String.duplicate("+---", width) <> "+"
    true = length(rows) == height * 2 + 1
    true = Enum.all?(rows, &(byte_size(&1) == width * 4 + 1))
    [^wall | _] = rows
    ^wall = List.last(rows)

    for row <- 1..(2 * height - 1)//2 do
      <<?|, _::binary>> = Enum.at(rows, row)
      true = String.ends_with?(Enum.at(rows, row), "|")
    end

    cells = for y <- 0..(height - 1), x <- 0..(width - 1), do: {x, y}

    neighbors =
      Enum.reduce(cells, Map.new(cells, &{&1, []}), fn {x, y} = cell, graph ->
        east = x + 1 < width and :binary.at(Enum.at(rows, 2 * y + 1), 4 * x + 4) == ?\s
        south = y + 1 < height and :binary.at(Enum.at(rows, 2 * y + 2), 4 * x + 1) == ?\s
        graph = if east, do: connect(graph, cell, {x + 1, y}), else: graph
        if south, do: connect(graph, cell, {x, y + 1}), else: graph
      end)

    true = Enum.sum_by(neighbors, fn {_cell, edges} -> length(edges) end) == 2 * (width * height - 1)
    true = flood([{0, 0}], neighbors, MapSet.new()) == MapSet.new(cells)
  end

  def main(["mandelbrot"]) do
    for y <- 0..21 do
      row =
        for x <- 0..59, into: "" do
          re = -2.0 + (3.0 / 59) * x
          im = -1.0 + (2.0 / 21) * y
          <<pixel(re, im, re, im, re * re + im * im, 0)>>
        end

      IO.puts(row)
    end
  end

  def main(["upto100"]) do
    expressions = expressions(2, "1")

    matches =
      Enum.filter(expressions, fn expression ->
        terms = Regex.scan(~r/[+-]?\d+/, expression)
        Enum.sum_by(terms, fn [term] -> integer(term) end) == 100
      end)

    11 = length(matches)
    each_line(matches)
  end

  def main(["streaming-fizzbuzz", start, count]) do
    start = integer(start)
    offsets = 1..integer(count)//1
    tuples = Enum.map_join(offsets, ", ", fn offset -> "{#{start + offset}, \"#{label(start + offset)}\"}" end)
    labels = Enum.map_join(offsets, ", ", fn offset -> "\"#{label(offset)}\"" end)
    each_line(["[#{tuples}]", "[#{labels}]"])
  end

  defp integer(value), do: String.to_integer(value)
  defp integers(values), do: Enum.map(values, &integer/1)
  defp each_line(values), do: Enum.each(values, &IO.puts/1)
  defp population(value), do: Enum.sum(Integer.digits(value &&& 255, 2))
  defp fibonacci(index), do: fibonacci(index, 0, 1)
  defp fibonacci(0, result, _), do: result
  defp fibonacci(index, current, next), do: fibonacci(index - 1, next, current + next)

  defp fraction(0, _base, numerator, denominator), do: {numerator, denominator}

  defp fraction(index, base, numerator, denominator) do
    fraction(div(index, base), base, numerator * base + rem(index, base), denominator * base)
  end

  defp connect(graph, first, second) do
    graph
    |> Map.update!(first, &[second | &1])
    |> Map.update!(second, &[first | &1])
  end

  defp flood([], _graph, visited), do: visited

  defp flood([cell | next], graph, visited) do
    if MapSet.member?(visited, cell) do
      flood(next, graph, visited)
    else
      flood(Map.fetch!(graph, cell) ++ next, graph, MapSet.put(visited, cell))
    end
  end

  defp pixel(_re, _im, _zr, _zi, _magnitude, 30), do: 32
  defp pixel(_re, _im, _zr, _zi, magnitude, count) when magnitude > 4.0, do: 63 - count

  defp pixel(re, im, zr, zi, _magnitude, count) do
    a = zr * zr
    b = zi * zi
    pixel(re, im, a - b + re, 2 * zr * zi + im, a + b, count + 1)
  end

  defp expressions(10, expression), do: [expression]

  defp expressions(digit, expression) do
    for operator <- ["", "+", "-"], next <- expressions(digit + 1, "#{expression}#{operator}#{digit}"), do: next
  end

  defp label(value) when rem(value, 15) == 0, do: "fizzbuzz"
  defp label(value) when rem(value, 3) == 0, do: "fizz"
  defp label(value) when rem(value, 5) == 0, do: "buzz"
  defp label(value), do: Integer.to_string(value)
end

SnippetOracles.main(System.argv())
