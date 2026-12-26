# Prints the modules' functions and macros the expander keeps tables of
# (crates/exnative-expander/src/kernel.rs), as pinned Elixir's __info__/1
# gives them, one `TABLE NAME/ARITY` line each, for
# `expander-compare --kernel-info`.
tables = [
  {"kernel-function", Kernel.__info__(:functions)},
  {"kernel-macro", Kernel.__info__(:macros)},
  {"application-macro", Application.__info__(:macros)},
  {"bitwise-function", Bitwise.__info__(:functions)},
  {"bitwise-macro", Bitwise.__info__(:macros)},
  {"exunit-function", ExUnit.Assertions.__info__(:functions)},
  {"exunit-macro", ExUnit.Assertions.__info__(:macros)},
  {"special-form", Kernel.SpecialForms.__info__(:macros)}
]

for {table, entries} <- tables, {name, arity} <- entries do
  IO.puts("#{table} #{name}/#{arity}")
end
