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
