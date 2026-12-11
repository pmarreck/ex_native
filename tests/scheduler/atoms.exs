# Writes to OUT every atom the beams under BUILD hold, sorted, for the
# builds the project scheduler oracle compares (oracle.sh) to create first.
#
# A map orders its atom keys by when each atom was created, and parallel
# workers create atoms in whatever order they load modules, so two builds
# of a project with Elixir's own scheduler differ wherever compiling
# depends on a map's order: a macro that defines functions from a map's
# entries (Mint.HTTP2.Frame), the field order of an expanded %Struct{}
# (Ecto.Query's, in debug info) and term_to_binary of a map. Each
# compared build creates these atoms first, in this order, so that all
# create them in one order. A first build with Elixir's scheduler provides
# them. Atoms that only compiling creates, in no beam, are still created in
# the order the workers reach them.
#
# Usage: elixir atoms.exs BUILD OUT
[build, out] = System.argv()

atoms =
  for beam <- Path.wildcard(Path.join(build, "**/*.beam")),
      {:ok, {_, [atoms: atoms]}} = :beam_lib.chunks(String.to_charlist(beam), [:atoms]),
      {_, atom} <- atoms,
      uniq: true,
      do: Atom.to_string(atom)

File.write!(out, :erlang.term_to_binary(Enum.sort(atoms)))
