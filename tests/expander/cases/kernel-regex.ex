# Regular expressions: ~r of plain text with each modifier, two in
# either order, an escaped delimiter, escapes PCRE2 reads, a verb, an
# empty pattern and a pattern over lines, and ~r with interpolation,
# with and without modifiers.
defmodule ExpanderCase.KernelRegex do
  def modifiers do
    [~r/x/, ~r/x/i, ~r/x/x, ~r/x/s, ~r/x/m, ~r/x/u, ~r/x/f, ~r/x/U, ~r/x/iu, ~r/x/ui]
  end

  def escapes do
    [~r/a\/b/, ~r{a\}b}, ~r/a\nb\d+\\/, ~r/(*LIMIT_MATCH=6)b|(a+)+$/, ~r//u, ~r/#PID<[0-9.]+>/, ~r/a
b/m]
  end

  # Backreferences need backtracking. Extended mode treats the open group as a comment.
  def valid, do: {~r/(a)\1/, ~r/#(/x, ~r/\x{100}/u, ~r/text/ss, ~r/text/r}

  def raw, do: {~R/^(foo)\1$/, ~R/abc\d+/i, ~R/^#{name}$/}

  # Compare the actual exported version and code, including a mixed
  # option list, repeated modifiers and an escaped NUL.
  def exported, do: {~r/ex/E, ~R/^abc$/iE, ~r/ä/suE, ~r/(*UTF)x/E, ~r/foo/EE, ~r/a\x{0}/E}

  # Neither the incomplete group nor the unknown modifier is checked until runtime.
  def deferred(x), do: {~r/(#{x}/, ~r/#{x}/z}

  def interpolated(x), do: {~r/^#{x}$/, ~r/a#{x}\d/iu}
end

defmodule ExpanderCase.RegexBuilder do
  defmacro headers(name, lines) do
    pattern = ~r/^#{Regex.escape(name)}:\s(?<content>[^\n]*)$/imx
    Macro.escape({Regex.scan(pattern, lines, capture: ["content"]),
                  Regex.run(pattern, "missing"), Regex.match?(pattern, lines),
                  pattern.opts, Regex.scan(pattern, lines, capture: [1, "missing", 0])})
  end

  defmacro other do
    re = Regex.compile!("(?<a>a)?(?<b>b)?", "su")
    Macro.escape({Regex.scan(re, "ab", capture: ["b", "a"]), re.opts,
                  Regex.scan(~r/|./u, "猫x"), Regex.scan(~r//s, "\r\n"),
                  Regex.scan(~r/(a)?(b)?/, "a"), Regex.scan(~r/a/, "x"),
                  Regex.scan(Regex.compile!(<<0, ?x>>), <<0, ?x, 0, ?x>>)})
  end

  defmacro scans do
    Macro.escape([
      Regex.scan(~r//, "\r\n"),
      Regex.scan(~r/a|/, "ab"),
      Regex.scan(~r/x*/, "axb"),
      Regex.scan(~r/(?=a)/, "aa"),
      Regex.scan(~r/\b/, "ab cd"),
      Regex.scan(~r/a/, "aa", capture: :none),
      Regex.scan(~r/(?<n>a)(b)?/, "aab", capture: ["n", "zz"]),
      Regex.scan(~r/(a)(b)?/, "aab", capture: [2, 1, 9]),
      Regex.scan(~r/^/m, "a\nb"),
      Regex.scan(~r/$/m, "a\r\nb"),
      Regex.scan(~r/(?=\r\n)|\n/s, "\r\n"),
      Regex.scan(~r/a/, "aaa", capture: :first),
      Regex.scan(~r/(a)|b/, "ab", capture: :all_but_first),
      Regex.scan(~r/\w*?/, "ab"),
      Regex.scan(~r/a*?/, "aa"),
      Regex.scan(~r/(?<!a)|b/, "ab")
    ])
  end
end

defmodule ExpanderCase.RegexConsumer do
  require ExpanderCase.RegexBuilder
  def headers, do: ExpanderCase.RegexBuilder.headers("X+a", "x+a: first\nXaa: no\nX+A: second")
  def other, do: ExpanderCase.RegexBuilder.other()
  def scans, do: ExpanderCase.RegexBuilder.scans()
end
