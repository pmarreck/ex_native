defmodule NativeMalformedGraphemeContract do
  def main do
    for input <- [
          <<"👾", 255>>,
          <<"©", 255>>,
          <<"a\u0301", 255>>,
          <<"A👾", 255>>,
          <<"🇺🇸", 255>>,
          <<"👩‍🔬", 255>>,
          <<"👾", 255, "A">>,
          <<"👾x", 255>>,
          <<"👾\u200D", 255>>,
          <<"\u0600👾", 255>>,
          <<"A\u0600👾", 255>>,
          <<255, "👾", 255>>,
          <<"👾", 195>>,
          "👾\u0903\u200D👾",
          "👾\u200D\u0301👾",
          "👩‍🔬 and 🇺🇸",
          ""
        ] do
      print(fn -> String.length(input) end)
      print(fn -> String.graphemes(input) end)
      print(fn -> String.first(input) end)
      print(fn -> String.last(input) end)
      print(fn -> String.next_grapheme(input) end)
      print(fn -> String.next_grapheme_size(input) end)
      print(fn -> String.reverse(input) end)
      print(fn -> String.at(input, 0) end)
      print(fn -> String.at(input, 1) end)
      print(fn -> String.at(input, -1) end)
      print(fn -> String.slice(input, 0, 1) end)
      print(fn -> String.slice(input, 20, 0) end)
      print(fn -> String.split_at(input, 1) end)
      print(fn -> String.split(input, "") end)
      print(fn -> String.split(input, "", parts: 1) end)
      print(fn -> String.split(input, "", parts: 2) end)
      print(fn -> String.myers_difference("", input) end)
      print(fn -> String.myers_difference(input, "") end)
      print(fn -> String.myers_difference(input, "👾") end)
    end
    :ok
  end

  def bare do
    String.length(<<"👾", 255>>)
  end

  defp print(function) do
    IO.inspect(function.())
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
