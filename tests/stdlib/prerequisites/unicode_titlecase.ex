defmodule NativeUnicodeTitlecaseContract do
  def main do
    for text <- [
          "",
          "aBcD",
          "ß is a SHARP s",
          "ﬁN",
          "ǆOG",
          "ᾀ Σ",
          "𐐨Σ",
          "a\u0301Σ",
          "İΣ",
          "iΣ",
          "؀aΣ",
          "👾",
          <<"👾", 255, "ABC">>,
          <<"C\u0301", 255, "ABC">>,
          <<255, "ABC">>,
          <<195>>,
          <<255, "Σ">>
        ] do
      IO.inspect(message(text))
      IO.inspect(reason(text))
    end

    IO.inspect(:string.titlecase([]))
    IO.inspect(:string.titlecase([97, 98]))
    IO.inspect(:string.titlecase([223, 32, 97]))
    IO.inspect(:string.titlecase([0x1F80, 0x3A3]))
    IO.inspect(:string.titlecase([0xD800, 97]))
    IO.inspect(:string.titlecase([97, -1]))
    print_clause(fn -> :string.titlecase([-1]) end)
    print_clause(fn -> :string.titlecase([-1, 97]) end)
    :ok
  end

  def bare do
    :string.titlecase(<<255, "ABC">>)
  end

  defp message(text) do
    :string.titlecase(text)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp reason(text) do
    :string.titlecase(text)
  catch
    :error, reason -> {:error, reason}
  end

  defp print_clause(function) do
    IO.inspect(function.())
  rescue
    error in FunctionClauseError -> IO.puts(Exception.message(error))
  end
end
