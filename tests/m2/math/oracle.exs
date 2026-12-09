defmodule MathResultOracle do
  import Bitwise

  @sign 1 <<< 63
  @largest (1 <<< 64) - 1
  @infinity 0x7FF0000000000000

  def main(["--mpfr", cases, candidate]) do
    rows =
      cases
      |> File.stream!()
      |> Stream.drop(1)
      |> Enum.map(fn line ->
        [name, left, right, expected] = line |> String.trim_trailing("\n") |> String.split("\t")
        {name, left, right, expected}
      end)

    for {{name, left, right, expected}, actual} <- Enum.zip(rows, read_results(candidate, rows, true)) do
      case {expected, actual} do
        {"badarith", :badarith} -> :ok
        # Every function is exact or correctly rounded
        # (docs/decisions/0014-correctly-rounded-math.md), so each result is
        # MPFR's to the bit.
        {hexadecimal, actual} when is_integer(actual) and hexadecimal != "badarith" ->
          expected = String.to_integer(hexadecimal, 16)

          unless actual == expected do
            raise "#{name}(#{left}, #{right}) returned #{hex(actual)}, MPFR returned #{hex(expected)}"
          end

        _ ->
          raise "#{name}(#{left}, #{right}) differs from the MPFR result category"
      end
    end
  end

  def main([cases, reference | candidates]) do
    rows = read_cases(cases)
    verify_exports(rows)
    beam = read_results(reference, rows)

    for {row, result} <- Enum.zip(rows, beam) do
      check(reference, row, result, result)
    end

    for candidate <- candidates do
      native = read_results(candidate, rows)

      for {{row, expected}, actual} <- rows |> Enum.zip(beam) |> Enum.zip(native) do
        check(candidate, row, expected, actual)
      end
    end
  end

  defp read_cases(path) do
    path
    |> File.stream!()
    |> Stream.reject(&String.starts_with?(&1, "#"))
    |> Enum.map(fn line ->
      [name, arity, left, right, accuracy] = line |> String.trim_trailing("\n") |> String.split("\t")
      {name, String.to_integer(arity), left, right, accuracy}
    end)
  end

  defp verify_exports(rows) do
    exports =
      :math.module_info(:exports)
      |> Enum.reject(fn {name, _arity} -> name == :module_info end)
      |> MapSet.new(fn {name, arity} -> {Atom.to_string(name), arity} end)

    covered = MapSet.new(rows, fn {name, arity, _, _, _} -> {name, arity} end)

    if exports != covered do
      raise "OTP math exports and fixture differ: missing #{inspect(MapSet.difference(exports, covered))}, " <>
              "extra #{inspect(MapSet.difference(covered, exports))}"
    end
  end

  defp read_results(path, rows, errors? \\ false) do
    text = File.read!(path)

    unless String.ends_with?(text, "\n") do
      raise "#{path} is missing its final newline"
    end

    values =
      text
      |> binary_part(0, byte_size(text) - 1)
      |> String.split("\n")
      |> Enum.map(fn line ->
        case Integer.parse(line) do
          {bits, ""} when bits >= 0 and bits <= @largest ->
            if (bits &&& bnot(@sign)) >= @infinity, do: raise("#{path} contains a non-finite float")
            bits

          _ ->
            if errors? and line == "badarith" do
              :badarith
            else
              raise "#{path} is not a stream of unsigned binary64 bit patterns"
            end
        end
      end)

    unless length(values) == length(rows) do
      raise "#{path} has #{length(values)} values for #{length(rows)} cases"
    end

    values
  end

  defp check(path, {operation, arity, left, right, accuracy}, reference, actual) do
    location = "#{path}: #{operation}/#{arity} (#{left}, #{right})"

    case accuracy do
      <<"exact:", hexadecimal::binary>> ->
        exact = String.to_integer(hexadecimal, 16)

        unless actual == exact do
          raise "#{location} returned #{hex(actual)}, expected #{hex(exact)}"
        end

      <<"ulp:", allowance::binary>> ->
        limit = String.to_integer(allowance)
        distance = abs(ordered_bits(actual) - ordered_bits(reference))

        unless (actual &&& @sign) == (reference &&& @sign) and distance <= limit do
          raise "#{location} returned #{hex(actual)}, BEAM returned #{hex(reference)}, " <>
                  "distance #{distance} ULPs, limit #{limit}"
        end
    end
  end

  defp ordered_bits(bits) when bits < @sign, do: @sign + bits
  defp ordered_bits(bits), do: @largest - bits
  defp hex(bits), do: "0x" <> (bits |> Integer.to_string(16) |> String.pad_leading(16, "0"))
end

MathResultOracle.main(System.argv())
