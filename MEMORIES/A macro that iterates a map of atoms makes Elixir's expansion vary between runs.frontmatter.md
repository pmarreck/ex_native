---
description: "Code generated at compile time by iterating a map keyed by atoms comes out in the order the atoms were created; atoms the VM creates at boot come in a varying order that no preloading fixes, so an oracle of Elixir's expansion must put clauses that run the same in any order into one order."
datetime: 2026-12-12T10:21:09-05:00 # EST
tags: [expander, oracle, determinism, maps, atoms, elixir, erlang, otp, phoenix, postgrex, reproducibility, boot-atoms, canonical-order]
---
On the pinned OTP, a map's atom keys iterate in the order the atoms were
created, not by name: after `String.to_atom("zz_created_first")` and
then `String.to_atom("aa_created_second")`, a map of the two lists
`zz_created_first` first. Large maps follow a hash order that also
follows creation order: 100 fresh atoms created forward and in reverse
gave two different key orders, and the same order on a repeat.

Postgrex.ErrorCode defines `name_to_code/1` with
`for {name, errcodes} <- Enum.group_by(errcodes, &elem(&1, 1))`, a map
keyed by atoms, so two recordings of the expander's oracle in the sandbox
gave its 255 clauses in different orders. Phoenix templates add a second
source: `__mix_recompile__?/0` from `embed_templates` holds an MD5 hash
of the templates' absolute paths, which a check for paths in the recording
cannot see.

Creating the project's atoms first, in order (tests/scheduler/atoms.exs)
is not enough when some keys already exist as the VM starts: 8 of
Postgrex's 257 error names (`warning`, `internal_error`, ...) do, and
the VM creates its boot atoms in an order that came out five ways in 12
starts at `+S 2:2` (tests/scheduler/compare.exs notes it varies even
with one scheduler). The expander's oracle (2026-12-12) therefore puts
in argument order only the clauses of a definition that runs the same in
any order: literal arguments alone, no guards, none repeated, so any call
matches at most one clause; controls show a guard, a variable or a
repeated literal keeps Elixir's order. With that, a fixed build path and
atoms created first, eight recordings came out the same, where the third
had differed.

Record an expansion several times before trusting it (the first
recordings agreed and the third differed). Never sort clauses in
general: their order decides what runs.
