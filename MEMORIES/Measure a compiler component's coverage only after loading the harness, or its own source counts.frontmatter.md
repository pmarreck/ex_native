---
description: "Under :cover, a harness that loads Elixir code after instrumenting the tokenizer (Code.require_file, compile_file) runs that code through the instrumented modules, so lines only the harness's own source reaches count as covered; parse it first and evaluate the parsed form."
datetime: 2026-12-12T04:05:28-05:00 # EST
tags: [coverage, cover, erlang, elixir, tokenizer, parser, oracle, harness, measurement]
---
tests/parser/oracle_cover.exs measures which lines of Elixir's tokenizer
the parser corpus runs, by instrumenting elixir_tokenizer and
elixir_interpolation with :cover and then running the oracle. A first
version called `Code.require_file(oracle.exs)` after instrumenting, so
the tokenizer also tokenized oracle.exs itself: the call counts differed
from a measurement made inside the oracle (2026-12-12). The set of lines
run happened to be the same, but any line only the harness's own source
reached would have counted as covered, hiding a gap in the corpus.

The fix keeps the measured component out of the harness's own loading:
parse the harness before instrumenting (`Code.string_to_quoted!/2`),
then evaluate the parsed form (`Code.eval_quoted/3`), which does not
tokenize again. The counts then matched the in-oracle measurement byte for
byte, and the oracle's recordings were unchanged.

The same holds for any coverage of a compiler's own front end: whatever
the harness compiles after instrumentation is measured with the corpus.
