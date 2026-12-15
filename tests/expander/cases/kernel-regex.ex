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

  def interpolated(x), do: {~r/^#{x}$/, ~r/a#{x}\d/iu}
end
