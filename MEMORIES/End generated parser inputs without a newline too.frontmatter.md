---
description: "The parser enumeration ended every input with a newline after whole tokens, so millions of inputs never ended right after a token; every input of up to three characters, with and without a final newline, found six tokenizer disagreements there."
datetime: 2026-12-12T07:20:55-05:00 # EST
tags: [parser, tokenizer, enumeration, end-of-input, eof, characters, oracle, coverage, generator]
---
tests/parser/enumerate.exs writes each input with a trailing newline, so
`a:`, a final `?`, a comment ending the input and an incomplete sigil at
the end were never compared. A sweep of short character strings found them
in minutes. tests/parser/characters.lua now writes every input of one to
three characters of printable ASCII, tab, newline and carriage return, each
with and without a final newline (1,902,768 inputs; Elixir records them in
about four minutes and the parser compares them in half a minute), and
parserEnumeration holds every rejection placed and worded. Its oracle is
recorded apart: changing enumerate.exs or oracle.exs would record every
enumeration run again.
