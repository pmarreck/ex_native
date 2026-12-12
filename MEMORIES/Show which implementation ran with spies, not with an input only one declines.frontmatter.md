---
description: "A check that proved exn check used ExNative's parser by an input only that parser declined broke when the parser reached parity; spy executables that record what they are given show the path whatever the parsers agree on."
datetime: 2026-12-12T07:20:55-05:00 # EST
tags: [parser, frontend, spy, check, parity, exn-parser, exn-elixir, falsifiable, control]
---
tests/parser/frontend-parse.sh showed that `exn check` parsed with the
compiler's parser through an atom whose escapes are not UTF-8, which the
parser declined and Elixir rejected. Fixing that disagreement removed the
only such input, and the next one found (a final `?`) was a disagreement to
fix too. The check now runs `exn check` with `EXN_ELIXIR` naming a spy
elixir that logs the `EXN_PARSER` it receives, then with `EXN_PARSER`
naming a spy parser that logs each parse and runs exn. A control runs the
spy elixir without `EXN_PARSER` and must be told apart, and a mutant whose
spy dropped the variable failed the check.
