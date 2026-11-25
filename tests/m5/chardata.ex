defmodule NativeChardata do
  def main do
    text = List.first(System.argv(), "café💡")
    points = String.to_charlist(text)
    IO.puts(length(points))
    IO.puts(List.to_string(points))
    IO.puts(~c"code points é")
    IO.puts([~c"caf", ["é", ?/], [<<0xE2>>, <<0x82, 0xAC>>]])
    IO.puts(~s[one\ntwo])
    IO.puts(~S[one\ntwo])
    IO.puts(~C[raw\n])
    IO.puts(~w[café tea]c === [~c"café", ~c"tea"])
    IO.puts(~W[one\ntwo café]s === ["one\\ntwo", "café"])
    IO.puts(System.argv())
    IO.puts(List.to_string([]) === "")
  end

  def calendar do
    %Date{year: year, month: month, day: day} = ~D[2024-02-29]
    %Time{hour: hour, microsecond: {fraction, precision}} = ~T[12:34:56.123456]
    %NaiveDateTime{day: naive_day, second: second} = ~N[2024-02-29 12:34:56]
    %DateTime{time_zone: zone, utc_offset: offset} = ~U[2024-02-29 12:34:56Z]
    IO.puts(year)
    IO.puts(month)
    IO.puts(day)
    IO.puts(hour)
    IO.puts(fraction)
    IO.puts(precision)
    IO.puts(naive_day)
    IO.puts(second)
    IO.puts(zone)
    IO.puts(offset)
  end

  def bad_list do
    List.to_string([?A, 0xD800])
  end

  def invalid_segments do
    case System.argv() do
      ["later-binary"] -> List.to_string([<<255>>, "after"])
      ["interrupted"] -> List.to_charlist([<<0xE2>>, [8364]])
      ["invalid-continuation"] -> List.to_charlist([<<0xE2>>, <<0x82, ?f>>, "after"])
      ["incomplete"] -> List.to_charlist([<<0xE2>>, [<<0x82>>], []])
      ["after-split"] -> List.to_charlist([<<0xE2>>, <<0x82, 0xAC, 255, 97>>, "later"])
    end
  end

  def word_sigil do
    input = List.first(System.argv(), "café\u2003tea")
    words = ~w[head #{input} tail]s
    IO.puts(length(words))
    for word <- words, do: IO.puts(word)

    raw = <<255, 0xE2, 0x80, 0x83, 0, 0xC2, 0x85, 1>>
    IO.puts(String.split(raw) === [<<255>>, <<0>>, <<1>>])
    stuck = "a\u00A0b\u2007c\u202Fd"
    IO.puts(String.split(stuck) === [stuck])
    IO.puts(String.split("\t\u1680\u3000") === [])

    length = byte_size(input)
    <<_::1, unaligned::binary-size(^length), 0::7>> = <<1::1, input::binary, 0::7>>
    IO.puts(String.split(unaligned) === String.split(input))
  end

  def word_sigil_charlists do
    input = List.first(System.argv(), "50 é")
    words = ~w[head #{input} tail]c
    IO.puts(length(words))
    for chars <- words, do: IO.puts(List.to_string(chars))
    IO.puts(:lists.map(&String.to_charlist/1, []) === [])

    mapped = :lists.map(word_mapper(input), mapper_items())
    for word <- mapped, do: IO.puts(word)
    IO.puts(length(:lists.map(&byte_size/1, System.argv())))
  end

  def trim_edges do
    text = List.first(System.argv(), "café")
    input = <<" \u00A0", text::binary, "\u2007\u202F\t">>
    IO.puts(String.trim(input))
    IO.puts(String.trim_leading(input) === <<text::binary, "\u2007\u202F\t">>)
    IO.puts(String.trim_trailing(input) === <<" \u00A0", text::binary>>)
    IO.puts(String.trim(<<0xC2, 0xA0, 255, 0xE3, 0x80, 0x80>>) === <<255>>)
    IO.puts(String.trim(<<32, 0xE2, 0x80, 32>>) === <<0xE2, 0x80>>)
    IO.puts(String.trim("\u00A0\u202F\u2007") === "")

    length = byte_size(input)
    <<1::1, unaligned::binary-size(^length), 0::7>> = <<1::1, input::binary, 0::7>>
    IO.puts(String.trim(unaligned) === String.trim(input))

    IO.puts(String.trim_leading("abababa", "aba") === "baba")
    IO.puts(String.trim_trailing("abababa", "aba") === "abab")
    IO.puts(String.trim("abababa", "aba") === "b")
    IO.puts(String.trim("éé", "é") === "")
    IO.puts(String.trim("", "abc") === "")
    IO.puts(String.trim_trailing("a", "abc") === "a")
    IO.puts(String.trim(<<0, 255, 0, 255, 1, 0, 255>>, <<0, 255>>) === <<1>>)
    IO.puts(String.trim_leading(unaligned, " \u00A0") === <<text::binary, "\u2007\u202F\t">>)
  end

  def trim_empty_pattern do
    String.trim_trailing("untouched", "")
  end

  defp word_mapper(suffix) do
    IO.puts("mapper")
    fn word ->
      IO.puts(word)
      <<word::binary, suffix::binary>>
    end
  end

  defp mapper_items do
    IO.puts("items")
    ["a", "b"]
  end

  def bad_binary do
    String.to_charlist(<<65, 0xE2, 0x82>>)
  end

  def bad_puts do
    IO.puts("before")
    IO.puts(["A", <<255>>])
  end
end
