---
description: "A new tests/parser/cases file that Elixir rejects must be added to expected-errors.txt and the placed and worded lists, or parserOracle fails and the error's position and wording go unpinned."
datetime: 2026-12-12T03:02:58-05:00 # EST
tags: [parser, oracle, corpus, cases, rejected, expected-errors, placed, worded, ratchet]
---
The parser corpus includes tests/parser/cases. A case Elixir accepts needs
nothing else: parserComparison runs with `--require-accepted` and fails on
any accepted file whose tree differs.

A case Elixir rejects (named `reject-*.exs`) changes what the oracle
records, so it must join these lists, each sorted with `LC_ALL=C sort`:

- `tests/parser/expected-errors.txt`, the files Elixir fails to parse.
  parserOracle compares it with the oracle's errors and fails on any
  difference, which is how the omission first shows (2026-12-12).
- `tests/parser/placed-{plain,columns,tokens}.txt` and
  `tests/parser/worded-{plain,columns}.txt`: ratchets that keep the
  parser's error at Elixir's position and with Elixir's whole
  `{meta, message, token}`. Without them nothing fails, but the case no
  longer pins its error.

Check membership before adding it: record the case alone with
`elixir tests/parser/oracle.exs OUT probe=DIR`, then run
`parser-compare --frames OUT/SET.frames --set SET --errors
--write-placed P --write-worded W probe=DIR` for each set.
