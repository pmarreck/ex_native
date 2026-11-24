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

  def bad_binary do
    String.to_charlist(<<65, 0xE2, 0x82>>)
  end

  def bad_puts do
    IO.puts("before")
    IO.puts(["A", <<255>>])
  end
end
