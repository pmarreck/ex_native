defmodule MessageValues do
  # Messages about a value show it as inspect/1 does.
  def run do
    # Whole numbers up to 1.0e16 keep their digits. Others take the shorter
    # form, and those from 2^53 always the one with an exponent.
    floats = [
      0.0, -0.0, 1.0, -1.5, 0.1, 0.001, 0.0001, 0.00012345, 1.0e-7, -1.234567e-10,
      100.0, 1000.0, 123456.0, 1.0e15, 9.99963e15, 1.0e16, 1.5e16, 1.0e20, -1.0e20,
      123456.789, 9007199254740991.0, 9007199254740992.0, 1234567890123456.5,
      1.7976931348623157e308, 2.2250738585072014e-308, 5.0e-324, 0.30000000000000004,
      1000000000000000.25, -1000000000000000.25, 1000000000000000.75, 1.0e-323
    ]

    for float <- floats, do: IO.puts(float(float))
    for range <- [1..3, 3..1//-1, 3..1//1, 1..9//4, -2..2, 5..5], do: IO.puts(range(range))
    IO.puts(nested({1..2, [1.0e20, 2.5]}))

    # A value ends with "..." after 200 items.
    for size <- [51, 200, 201], do: IO.puts(missing_key(Enum.to_list(1001..(1000 + size))))
    :ok
  end

  defp float(value) do
    7.25 = value
    "none"
  rescue
    e in MatchError -> Exception.message(e)
  end

  defp range(value) do
    7..8//1 = value
    "none"
  rescue
    e in MatchError -> Exception.message(e)
  end

  defp missing_key(key) do
    Map.fetch!(%{[0] => 1}, key)
    "none"
  rescue
    e in KeyError -> Exception.message(e)
  end

  defp nested(value) do
    {7..8//1, _} = value
    "none"
  rescue
    e in MatchError -> Exception.message(e)
  end
end
