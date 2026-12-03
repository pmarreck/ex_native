defmodule NativeUnicodeGraphemeContract do
  def main do
    for encoded <- System.argv() do
      decoded = :binary.decode_hex(encoded)
      IO.inspect(cluster(decoded))
    end

    for text <- [
          "",
          "x",
          "a\r\n",
          "é",
          "a\u0301",
          "👩‍🔬",
          "🇺🇸",
          "\u0600",
          "\u0600\u0600",
          "\u0600\r",
          "\u0600👾",
          "한",
          "क्‍ष",
          <<255, 65>>,
          <<195>>,
          <<"x", 255>>,
          <<"a\u0301", 255>>,
          <<"👾", 255>>,
          <<"©", 255>>,
          <<"👩‍🔬", 255>>,
          <<"👾\u200D", 255>>,
          <<"🇺🇸", 255>>,
          <<"한", 255>>,
          <<"क्‍ष", 255>>,
          <<"\u0600👾", 255>>,
          <<"\u0600", 255>>,
          <<"\u0600a\u0301", 255>>,
          <<"\r\n", 255>>,
          "👾\u200D\u0301👾",
          "👾\u0903\u200D👾"
        ] do
      IO.inspect(cluster(text))
    end

    :ok
  end

  def bare do
    :unicode_util.gc(<<"👾", 255>>)
  end

  defp cluster(text) do
    :unicode_util.gc(text)
  catch
    :error, reason -> {:raised, reason}
  end
end
