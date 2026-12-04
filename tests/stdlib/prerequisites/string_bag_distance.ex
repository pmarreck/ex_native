defmodule NativeStringBagDistanceContract do
  def main do
    inputs = [
      "", "a", "ab", "abc", "aaaa", "abbc", "abba", "baba", "abcabc", "á",
      "á", "áá", "λaλ", "👩🏽‍💻", "👩🏽‍💻👩‍💻", "🇺🇸🇨🇦", "\r\nx", <<255, ?a>>,
      <<226, 130, ?a>>, <<"👩", 255>>, <<0, 0, 255>>
    ]
    for left <- inputs, right <- inputs, do: IO.inspect(score(left, right))
    IO.inspect(score("", :invalid))
    IO.inspect(score(:invalid, ""))
    IO.inspect(score(:invalid, "x"))
    IO.inspect(score("x", [:invalid]))
    :ok
  end

  defp score(left, right) do
    value = String.bag_distance(left, right)
    <<bits::unsigned-64>> = <<value::float-64>>
    {:ok, bits}
  rescue
    ArgumentError -> :argument_error
    FunctionClauseError -> :function_clause
  end
end
