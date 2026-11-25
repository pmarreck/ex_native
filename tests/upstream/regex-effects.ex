defmodule NativeRegexEffects do
  def main do
    [pattern | options] = System.argv()
    case compile(pattern) do
      {:ok, regex} -> IO.puts(Regex.source(regex))
      {:error, {message, offset}} ->
        IO.puts(List.to_string(message))
        IO.puts(offset)
    end

    case Regex.compile(show("invalid pattern", pattern), "uyZx") do
      {:error, {:invalid_option, rest}} -> IO.puts(rest)
    end

    first = Regex.split(traced_regex(), show("subject first call", "a:b"), include_captures: true)
    second = String.split(show("subject second call", "a:b"), traced_regex())
    IO.puts(Enum.join(first, "-"))
    IO.puts(Enum.join(second, "-"))

    regex =
      if options == [] do
        Regex.compile!("same")
      else
        Regex.compile!("same", "i")
      end

    IO.puts(Regex.source(regex))
    IO.puts(inspect(Regex.opts(regex)))
  end

  defp compile(pattern), do: Regex.compile(show("compile", pattern))
  defp traced_regex, do: show("regex", ~r/:/)

  def escape_only do
    IO.puts(Regex.escape(<<"café. ", 255>>) === <<"café", 92, ?., 92, 32, 255>>)
  end

  def names_only do
    case Regex.names(~r/(?<z>z)(?<a>a)/) do
      ["a", "z"] -> IO.puts("sorted")
      _ -> IO.puts("unexpected")
    end
  end

  def inspection do
    [pattern] = System.argv()
    IO.puts(inspect(~r[\\\#{2,}]iu))
    IO.puts(inspect(~r" \\/ "))
    IO.puts(inspect(Regex.compile!(<<0, 7, 8, 27, 127, 255, "/">>)))
    IO.puts(inspect(Regex.compile!("\u200B\u2061\uFFFEé", "u")))
    IO.puts(inspect(Regex.compile!(pattern, "im")))

    fallback = Regex.compile!(pattern, [:ucp, {:newline, :anycrlf}])
    IO.puts(inspect(fallback))
    IO.puts(inspect(fallback, printable_limit: 1, limit: 1))
    IO.puts(inspect(fallback, binaries: :as_binaries, base: :hex, limit: 10))
    IO.puts(inspect(fallback, pretty: true, width: 12))
    IO.puts(inspect({:wrapped, fallback}, pretty: true, width: 16))
    IO.puts(inspect(Regex.compile!(pattern, newline: :anycrlf)))
  end

  def inspection_metadata do
    source = List.first(System.argv(), "a\\/b")
    IO.puts(inspect(%Regex{source: source, opts: [:caseless, :multiline]}))
    IO.puts(inspect(%Regex{source: source, opts: [:dotall, {:newline, :anycrlf}]}))
  end

  defp show(marker, value) do
    IO.puts(marker)
    value
  end
end
