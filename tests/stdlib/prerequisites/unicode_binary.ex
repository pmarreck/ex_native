defmodule ErlangUnicodeNormalizationContract do
  def main do
    input =
      case Enum.at(System.argv(), 0, "nfc") do
        "malformed" -> <<"e\u0301", 255, "fruit">>
        "truncated" -> <<"t", 226, 130>>
        "pictograph" -> <<"😀", 255>>
        value -> value
      end

    IO.inspect(normalize(:nfc, input), binaries: :as_binaries)
    IO.inspect(normalize(:nfd, input), binaries: :as_binaries)
    IO.inspect(normalize(:nfkc, input), binaries: :as_binaries)
    IO.inspect(normalize(:nfkd, input), binaries: :as_binaries)
  end

  defp normalize(form, input) do
    case form do
      :nfc -> :unicode.characters_to_nfc_binary(input)
      :nfd -> :unicode.characters_to_nfd_binary(input)
      :nfkc -> :unicode.characters_to_nfkc_binary(input)
      :nfkd -> :unicode.characters_to_nfkd_binary(input)
    end
  rescue
    error in ArgumentError -> {:badarg, Exception.message(error)}
  end
end
