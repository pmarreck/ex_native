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

  def bytes_only do
    IO.puts(<<0, ?x>> =~ <<0>>)
  end
end
