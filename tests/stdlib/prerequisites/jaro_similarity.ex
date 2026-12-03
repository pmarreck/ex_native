defmodule NativeJaroSimilarityContract do
  def main, do: main(System.argv())

  def main(arguments) do
    pairs(arguments)

    for {left, right} <- [
          {"", ""},
          {"abc", "xyz"},
          {"michelle", "michael"},
          {"Édouard", "Claude"},
          {"🇺🇸e\u0301👩‍🔬", "🇺🇸é👩‍🔬"},
          {"👾\u0903\u200D👾", "👾\u0903\u200D👾x"},
          {"abc\r\nab", "\r\nababc"},
          {"", <<255, 65>>},
          {<<255, 65>>, <<255, 65>>},
          {<<255, 65>>, ""},
          {<<"x", 255, "y">>, "z"},
          {<<255, :binary.copy(<<1>>, 70)::binary>>, "z"},
          {<<255, :binary.copy(<<1>>, 210)::binary>>, "z"},
          {"z", <<"a\u0301", 255, "b">>},
          {"z", <<"x👾", 255, "y">>},
          {<<"©", 255>>, <<"©", 255>>}
        ] do
      IO.inspect(public_message(left, right))
      IO.inspect(raw_message(left, right))
      IO.inspect(raw_reason(left, right))
    end

    :ok
  end

  def bare do
    String.jaro_distance(<<"x", 255, "y">>, "z")
  end

  defp pairs([]), do: :ok

  defp pairs([left, right | rest]) do
    IO.inspect(String.jaro_distance(left, right))
    IO.inspect(:string.jaro_similarity(left, right))
    pairs(rest)
  end

  defp public_message(left, right) do
    String.jaro_distance(left, right)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp raw_message(left, right) do
    :string.jaro_similarity(left, right)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp raw_reason(left, right) do
    :string.jaro_similarity(left, right)
  catch
    :error, reason -> {:error, reason}
  end
end
