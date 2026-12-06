defmodule StringAtomSeeds do
  # Existing-atom lookups of atoms that only unreached definitions and an
  # unreferenced module name. An embedded BEAM release loads every module, so
  # all of them exist there; the reference run loads both modules explicitly.
  # IO.puts with iodata keeps the program free of inspection and of Kernel
  # macro expansions such as <>.
  def main do
    observe([
      "Elixir.StringAtomSeeds",
      "seed_from_an_unreached_export",
      "seed_from_an_unreached_body",
      "seed_from_a_pattern",
      "seed_inside_a_literal_pair",
      "Elixir.StringAtomSeedsUnreferenced",
      "seed_from_an_unreferenced_module",
      "never_an_atom_anywhere_20261206"
    ])

    same = :erlang.binary_to_existing_atom("seed_from_a_pattern") === String.to_atom("seed_from_a_pattern")
    IO.puts(["same atom: ", Atom.to_string(same)])
    IO.puts("completed")
  end

  defp observe([]), do: :ok

  defp observe([name | rest]) do
    IO.puts([name, " -> ", lookup(name)])
    observe(rest)
  end

  defp lookup(name) do
    Atom.to_string(String.to_existing_atom(name))
  rescue
    ArgumentError -> "missing"
  end

  def seed_from_an_unreached_export, do: :seed_from_an_unreached_body
  def match(:seed_from_a_pattern), do: :matched
  def literal, do: {:marker, {:seed_inside_a_literal_pair, 1}}
end

defmodule StringAtomSeedsUnreferenced do
  def never_called, do: :seed_from_an_unreferenced_module
end
