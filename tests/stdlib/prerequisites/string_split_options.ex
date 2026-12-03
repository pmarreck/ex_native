defmodule NativeStringSplitOptionsContract do
  def main do
    compiled = :binary.compile_pattern(["--", ","])

    for pattern <- ["", ",", [], ["--", ","], compiled] do
      IO.inspect(split(",a,--b,,", pattern, [{:parts, 2}, {:parts, 3}, {:unused, :yes}]))
      IO.inspect(split(",a,--b,,", pattern, [:garbage, {:parts, 3}, {:trim, true}]))
      IO.inspect(split(",a,--b,,", pattern, [parts: 1]))
      IO.inspect(split(",a,--b,,", pattern, [parts: 123456789012345678901234567890]))
      IO.inspect(split(",a,--b,,", pattern, [trim: :truthy]))
      IO.inspect(split("", pattern, [trim: nil]))
      IO.inspect(split("", pattern, [trim: :truthy]))
      IO.inspect(split("", pattern, [parts: 0]))
      IO.inspect(split("", pattern, [parts: :invalid]))
      IO.inspect(split("", pattern, [parts: 1.5]))
      IO.inspect(split("", pattern, :invalid_options))
    end

    IO.inspect(split("a,b", ["", ","], [parts: 2]))
    IO.inspect(split("a,b", ["", ","], [parts: 1]))
    IO.inspect(split("a,b", ["", ","], [parts: 0]))
    IO.inspect(split("a,b", ["", ","], [trim: :truthy]))
    IO.inspect(split(<<97, 255, 44, 98>>, "", [parts: 3, trim: true]))
  end

  defp split(text, pattern, options) do
    String.split(text, pattern, options)
  rescue
    exception in [ArgumentError, FunctionClauseError] -> Exception.message(exception)
  end
end
