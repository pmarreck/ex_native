# Lowercase sigils read their text's escapes and keep its
# interpolations: ~c, ~s and ~w with control characters, a byte, code
# points with and without braces, an escaped delimiter and a backslash,
# and ~c and ~s with interpolations.
defmodule ExpanderCase.KernelSigilEscapes do
  def escapes do
    {~c"a\nb\x41", ~s(a\tbé\u{1F600}), ~s(a\)b\\c), ~w(a\sb c), ~s(\0\a\b\d\e\f\r\v\q)}
  end

  def interpolated(x), do: {~s(a\t#{x}b), ~c"a#{x}\n"}
end
