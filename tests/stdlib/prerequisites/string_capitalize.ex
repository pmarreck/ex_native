defmodule NativeStringCapitalizeContract do
  def main do
    for text <- [
          "",
          "abcd",
          "ABCD",
          "ß IS A SHARP S",
          "ﬁN",
          "ǆOG",
          "ᾀ Σ",
          "𐐨Σ",
          "a\u0301Σ",
          "İΣ",
          "iΣ",
          "İSTANBUL",
          "i\u0307ST",
          "؀aΣ",
          "👾",
          <<"👾", 255, "ABC">>,
          <<"C\u0301", 255, "ABC">>,
          <<255, "ABC">>,
          <<195>>,
          <<255, "Σ">>,
          "👾\u0903\u200D👾"
        ] do
      print(fn -> String.capitalize(text) end)
      print(fn -> String.capitalize(text, :default) end)
      print(fn -> String.capitalize(text, :ascii) end)
      print(fn -> String.capitalize(text, :greek) end)
      print(fn -> String.capitalize(text, :turkic) end)
    end

    :ok
  end

  def bare do
    String.capitalize(<<"👾", 255>>)
  end

  defp print(function) do
    IO.inspect(function.())
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
