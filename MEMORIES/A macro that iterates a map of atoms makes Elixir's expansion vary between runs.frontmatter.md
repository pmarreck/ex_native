---
description: "Code generated at compile time by iterating a map keyed by atoms comes out in the order the atoms were created, which a parallel build changes from run to run, so an oracle of Elixir's expansion must fix atom creation order or accept those orders."
datetime: 2026-12-12T10:21:09-05:00 # EST
tags: [expander, oracle, determinism, maps, atoms, elixir, erlang, otp, phoenix, postgrex, reproducibility]
---
On the pinned OTP, a map's atom keys iterate in the order the atoms were
created, not by name: after `String.to_atom("zz_created_first")` and
then `String.to_atom("aa_created_second")`, a map of the two lists
`zz_created_first` first. Large maps follow a hash order, which also
moved between runs.

Postgrex.ErrorCode defines `name_to_code/1` with
`for {name, errcodes} <- Enum.group_by(errcodes, &elem(&1, 1))`, a map
keyed by atoms, so two recordings of the expander's oracle in the sandbox
gave its 255 clauses in different orders. Phoenix templates add a second
source: `__mix_recompile__?/0` from `embed_templates` holds an MD5 hash
of the templates' absolute paths, which a check for paths in the recording
cannot see.

Record an expansion twice before trusting it, and for a run-dependent
module either fix the inputs (a build path that stays the same, the
project's atoms created first in order as tests/scheduler/atoms.exs does)
or compare such definitions in any clause order Elixir itself produces.
Never sort clauses in general: their order decides what runs.
