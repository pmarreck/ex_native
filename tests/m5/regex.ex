defmodule NativeRegexFixture do
  def main do
    input = List.first(System.argv(), "É-É")
    pattern = ~r/^(\p{L}+)-\1$/iu
    IO.puts(Regex.match?(pattern, input))
    IO.puts("foobar" =~ ~r/foo(?=bar)/)
    IO.puts(String.match?("FOO", ~r/^foo$/i))
    IO.puts(Regex.match?(~R/^(foo)\1$/, "foofoo"))
    IO.puts(Regex.match?(~r/^x$/ms, "y\r\nx\r\nz"))
    IO.puts(Regex.match?(~r/^\x{00}x$/, <<0, ?x>>))
    %Regex{source: source} = pattern
    IO.puts(source === ~S/^(\p{L}+)-\1$/)
    IO.puts(~r/ex/E === ~r/ex/E)
    IO.puts(~r/ex/ === ~r/ex/)
    IO.puts(<<0, ?x>> =~ <<0>>)
  end

  def invalid do
    Regex.match?(~r/é/u, <<255>>)
  end

  def captures do
    input = List.first(System.argv(), "xb!")

    result =
      case Regex.run(~r/(a)?(b)(c)?/, input) do
        ["b", "", "b"] -> :missing_optional
        ["abc", "a", "b", "c"] -> :all_captured
        nil -> :no_match
      end

    IO.puts(result)
    IO.puts(Regex.run(~r/(a)?/, "x") === [""])
    IO.puts(Regex.run(~r/(a)\x00(b)/, <<?x, ?a, 0, ?b>>) === [<<?a, 0, ?b>>, "a", "b"])
    <<_::3, unaligned::binary-size(5), _::1>> = <<5::3, "xxéZ", 0::1>>
    IO.puts(Regex.run(~r/(é)(Z)/u, unaligned) === ["éZ", "é", "Z"])
  end

  def invalid_capture do
    Regex.run(~r/é/u, <<255>>)
  end

  def bytes_only do
    IO.puts(<<0, ?x>> =~ <<0>>)
  end
end
