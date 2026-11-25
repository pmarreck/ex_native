defmodule NativeBuiltinSigils do
  def atom_words do
    argument = List.first(System.argv(), "empty")
    text =
      case argument do
        "latin" ->
          IO.puts("selected latin")
          "café\u2003next"
        "with_nbsp" -> "first\u00a0second"
        "alias" -> URI
        "integer" -> -42
        "invalid" -> <<255>>
        "long" -> "éééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé"
        _ -> nil
      end

    try do
      words = ~w(first #{text} #{if argument == "duplicate", do: "first", else: ""} last)a
      IO.puts(hd(words) == :first)
      IO.puts(List.last(words) == :last)
      Enum.each(words, &IO.puts/1)
      IO.puts(~w(Foo.#{Bar}.Baz)a == [:"Foo.Elixir.Bar.Baz"])
    rescue
      error in ArgumentError -> IO.puts(error.message)
      SystemLimitError -> IO.puts("system limit")
    end
  end

  def unrestricted_atom_word do
    ~w(#{List.first(System.argv(), "")})a
  end

  def main do
    [word] = System.argv()
    IO.puts(~w(alpha #{word})s == ["alpha", word])
    IO.puts(~w(alpha #{word})c == [~c"alpha", String.to_charlist(word)])
    IO.puts(~w(alpha beta)a == [:alpha, :beta])
    IO.puts(~W(alpha #{word})s == ["alpha", ~S(#{word})])
    IO.puts(~W(alpha beta)c == [~c"alpha", ~c"beta"])
    IO.puts(~W(alpha beta)a == [:alpha, :beta])

    IO.puts(Regex.match?(~r/^#{word}\d+$/u, word <> "17"))
    IO.puts(Regex.match?(~R/\A\Q#{who}\E\z/, ~S(#{who})))

    ~D[2024-02-29] = %Date{year: 2024, month: 2, day: 29}
    ~T[12:34:56.789] = %Time{hour: 12, minute: 34, second: 56, microsecond: {789000, 3}}
    date = ~N[2024-02-29 01:02:03.004005]
    instant = ~U[2024-02-29 21:30:45.125Z]
    IO.puts(date.calendar == Calendar.ISO and date.day == 29 and date.microsecond == {4005, 6})
    IO.puts(instant.calendar == Calendar.ISO and instant.utc_offset == 0 and instant.std_offset == 0)
    IO.puts(instant.zone_abbr == "UTC" and instant.microsecond == {125000, 3})
  end
end
