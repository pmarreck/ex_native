[frontend] = System.argv()
File.mkdir_p!("struct-rename/stdlib")

# Keep the loader's sibling modules available while supplying a fixture-only stdlib.
for source <- Path.wildcard(Path.join(frontend, "*.exs")) do
  File.cp!(source, Path.join("struct-rename", Path.basename(source)))
end

File.write!("struct-rename/stdlib/struct_literal.ex", """
defmodule ExNative.Std.StructLiteral do
  def uri, do: %URI{path: "/literal"}
end
""")

Code.require_file("struct-rename/stdlib.exs")
binary = ExNative.Frontend.Stdlib.binary(StructLiteral)
{:ok, {StructLiteral, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, _}}]}} =
  :beam_lib.chunks(binary, [:debug_info])

[{{:uri, 0}, :def, _, [{_, [], [], {:%, _, [URI, {:%{}, _, fields}]}}]}] = info.definitions
"/literal" = Keyword.fetch!(fields, :path)
IO.puts("standard-library bytecode preserved the URI struct literal")
