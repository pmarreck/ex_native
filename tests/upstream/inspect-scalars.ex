defmodule NativeScalarInspect do
  def main do
    value =
      case List.first(System.argv(), "unicode") do
        "unicode" -> :こんにちは世界
        "decomposed" -> :"olá"
        "number" -> 123_456_789_012_345_678_901_234_567_890
        "float" -> -1.0e-10
        "decimal-limit" -> 9.999999999999998e15
        "exponent-limit" -> 1.0e16
        "negative-zero" -> -0.0
        "bits" -> <<String.duplicate(<<255>>, 200)::binary, 3::size(2)>>
        "binary" -> <<0, 255, 97>>
        _ -> nil
      end

    IO.puts(inspect(observe(value)))
  end

  defp observe(value) do
    IO.puts("evaluated")
    value
  end
end
