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

  def bad_binary do
    String.to_charlist(<<65, 0xE2, 0x82>>)
  end

  def bad_puts do
    IO.puts("before")
    IO.puts(["A", <<255>>])
  end
end
