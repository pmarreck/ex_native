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
    IO.puts(System.argv())
    IO.puts(List.to_string([]) === "")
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
