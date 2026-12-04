defmodule FloatConversionContract do
  def main do
    cases = [
      "0.0",
      "-0.0",
      "+0001.50",
      "2.2017764e+1",
      "-1,5",
      "1,5E-1",
      "1.0E-0",
      "1.00000000000000011102230246251565404236316680908203125",
      "1.00000000000000011102230246251565404236316680908203126",
      "1.7976931348623157e308",
      "1.7976931348623159e308",
      "2.2250738585072014e-308",
      "2.5e-324",
      "2.4e-324",
      "1.0e-325",
      "-1.0e-325325325",
      "1.0e83291083210",
      "-0.0e999999999",
      <<49, 46, 53, 0, 255>>,
      <<49, 46, 0, 53>>,
      unaligned("42.5"),
      "",
      "1",
      "1e2",
      "1.",
      ".5",
      "+",
      "1.0e+",
      "1.0e",
      " 1.0",
      "1.0\n",
      "1.0suffix",
      "1_0.5",
      "1.0_5",
      "Inf",
      "NaN",
      <<0xFF>>,
      <<1::1>>,
      :not_binary,
      [49, 46, 53]
    ]

    for value <- cases do
      observe(fn -> :erlang.binary_to_float(value) end)
      observe(fn -> apply(String, :to_float, [value]) end)
    end

    for value <- [
          [49, 44, 53],
          [49, 46, 48, 0, 255],
          [49, 46, 48, 0, 256],
          [49, 46, 48, 0, :bad_byte],
          [49, 46, 48 | <<>>],
          :not_list,
          [],
          "-1.0"
        ] do
      observe(fn -> :erlang.list_to_float(value) end)
      observe(fn -> apply(List, :to_float, [value]) end)
    end

    IO.inspect(bits(String.to_float("3.0")))
    IO.inspect(reason(fn -> :erlang.binary_to_float("1e2") end))
    IO.inspect(reason(fn -> :erlang.list_to_float([49, 46]) end))
    IO.inspect(reason(fn -> apply(String, :to_float, [:not_binary]) end))

    for input <- ["1e2", "3.14suffix", "1.0e+", "-0", "1,5", ".5"] do
      case Float.parse(input) do
        {value, rest} -> IO.inspect({bits(value), rest})
        :error -> IO.inspect(:error)
      end
    end
  end

  def bare, do: :erlang.binary_to_float("0.125")
  def list_bare, do: :erlang.list_to_float([49, 46, 53])

  defp unaligned(bytes) do
    packed = <<1::1, bytes::binary, 0::7>>
    size = byte_size(bytes)
    <<_::1, value::binary-size(^size), _::7>> = packed
    value
  end

  defp bits(value) do
    <<bits::64>> = <<value::float-64>>
    bits
  end

  defp observe(fun) do
    IO.inspect({:ok, bits(fun.())})
  rescue
    error in [ArgumentError, FunctionClauseError] ->
      IO.inspect({error.__struct__, Exception.message(error)})
  end

  defp reason(fun) do
    fun.()
    :unexpected_success
  catch
    :error, reason -> reason
  end
end
