# Derive every documented public zero-arity sequence from the pinned exports.
[fixture, exports] = System.argv()

names =
  for {name, 0} <- IO.ANSI.__info__(:functions),
      name not in [:enabled?, :syntax_colors],
      do: name

true = length(names) > 60
File.write!(exports, Enum.map(names, &"IO.ANSI.#{&1}/0\n"))

calls = Enum.map_join(names, "\n", &"    IO.inspect({#{inspect(&1)}, IO.ANSI.#{&1}()})")

File.write!(fixture, """
defmodule AnsiSequenceExports do
  def main do
#{calls}
    NativeAnsiSequences.configured()
    NativeAnsiSequences.parameterized()
    IO.puts("completed")
  end
end
""")
