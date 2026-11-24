defmodule NativeFloatText do
  def main do
    for hexadecimal <- System.argv() do
      bits = String.to_integer(hexadecimal, 16)

      case <<0::1, bits::64>> do
        <<_::1, value::float-64>> ->
          converted = Float.to_string(value)
          if "#{value}" !== converted, do: raise("interpolation changed the float text")
          IO.puts(converted)
          IO.puts(if hexadecimal === "3ff0000000000000", do: 1, else: value)

        _ ->
          IO.puts("invalid")
      end
    end
  end

  def regex do
    source = List.first(System.argv(), "")
    value = if source === "integer", do: 42, else: -0.0
    %Regex{source: pattern} = ~r/^#{value}$/
    IO.puts(pattern)
  end
end
