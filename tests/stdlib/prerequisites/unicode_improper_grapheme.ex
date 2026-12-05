defmodule NativeImproperGraphemeContract do
  def main do
    samples = [
      "",
      "a",
      "a\u0300z",
      "µz",
      "€z",
      "🇦🇿🇦z",
      "한z",
      "\u0600àz",
      "क्‍षz",
      "👾\u0903\u200D👾",
      "\r\nz",
      <<255, 122>>,
      <<"à", 255, 122>>,
      <<"👾", 255>>,
      <<226, 130, 122>>,
      <<240, 159, 166>>,
      <<237, 160, 128>>
    ]

    for bytes <- samples, offset <- %Range{first: 0, last: byte_size(bytes), step: 1} do
      <<left::binary-size(^offset), right::binary>> = bytes
      observe(:flat, [left | right])
      observe(:nested_head, [[left, []] | right])
      observe(:within_list, [[left | right], "tail"])
      observe(:single_child, [[left | right]])
      observe(:within_improper, [[left | right] | "tail"])
      observe(:two_children, [[left | <<>>], [<<>> | right]])
      observe(:after_integer, [97, [left | right], "tail"])
    end

    observe(:crlf, [13 | "\nz"])
    observe(:latin1, [65, [66, 67] | <<255>>])
    observe(:combining, [65, [0x0300, 67] | <<255>>])
    observe(:deep, [[[[["a" | "̀"] | "z"]]] | "tail"])
    observe(:negative, [-1 | "z"])
    observe(:out_of_range, [[0x110000 | "z"], "tail"])
    observe(:surrogate, [[0xD800 | "z"], "tail"])
    observe(:integer_suffix, [[1, 2, 3, 4, 5] | <<255>>])
    emit({:next, :string.next_grapheme([["a" | "̀"] | "z"])})
    emit({:next_error, :string.next_grapheme([[<<255>> | "z"] | "tail"])})
    emit({:next_codepoint, :string.next_codepoint([["a" | "̀"] | "z"])})
    emit({:next_codepoint_error, :string.next_codepoint([[<<255>> | "z"] | "tail"])})
    IO.puts("complete")
  end

  def bare_length, do: :string.length([["a" | "̀"] | "z"])
  def bare_grapheme, do: :unicode_util.gc([["a" | "̀"] | "z"])
  def bare_codepoint, do: :string.next_codepoint([["a" | "̀"] | "z"])

  defp observe(label, value) do
    emit({label, value, grapheme(value), codepoint(value), count(value)})
  end

  defp grapheme(value) do
    :unicode_util.gc(value)
  catch
    :error, reason -> {:raised, reason}
  end

  defp codepoint(value) do
    :unicode_util.cp(value)
  catch
    :error, reason -> {:raised, reason}
  end

  defp count(value) do
    {:ok, :string.length(value)}
  catch
    :error, reason -> {:error, reason}
  end

  defp emit(value),
    do: IO.puts(inspect(value, charlists: :as_lists, binaries: :as_binaries, limit: :infinity))
end
