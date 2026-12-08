# Elixir's syntax error messages

The parser reports every input pinned Elixir rejects at Elixir's line and
column. Parity also needs the rest of what `Code.string_to_quoted/2`
returns for a rejection, `{:error, {meta, message, token}}`:

- `meta`, a keyword list: `line` and `column`, and more keys for some
  errors, such as a missing terminator's `error_type`,
  `opening_delimiter`, `expected_delimiter`, `end_line` and `end_column`;
- `message`, a binary or a `{prefix, suffix}` pair of binaries;
- `token`, a binary, often empty.

The parser oracle already records that term for every rejected file and
input (`tests/parser/oracle.exs`), so the comparison needs no new
recording.

## Where Elixir's messages come from

1. **The tokenizer.** Each error site in `elixir_tokenizer.erl` builds its
   location, message and token. `format_error/1` converts them to binaries.
   Strings bring the errors of `elixir_interpolation.erl` (escapes,
   forbidden characters, missing terminators), and identifiers those of
   String.Tokenizer (`lib/elixir/unicode/tokenizer.ex`), such as the
   breakdown of a mixed-script identifier by script.
2. **The grammar's own errors.** The Erlang code of `elixir_parser.yrl`
   calls `return_error/2` with Elixir's messages, such as "unexpected
   comma. Parentheses are required to solve ambiguity in nested calls."
   That code is already adapted in `crates/exnative-syntax/src/lalr/`.
3. **yecc.** When no action applies, yecc's parser reports
   `["syntax error before: ", Text]`, where `Text` formats the lookahead
   token with `yecctoken2string/1` from OTP's
   `lib/parsetools/include/yeccpre.hrl`. Adapting that function brings
   OTP's Apache 2.0 notice with it.
4. `elixir:tokens_to_quoted/3` turns the parser's location into `meta`
   and the parts into binaries.

## Verification

parser-compare decodes Elixir's reason term from the frames and compares
the whole triple with the parser's for each input both reject. Each run
prints how many messages match, and a histogram of the message forms that
differ, which ranks the remaining work. Floors work as they do for
placement: corpus files whose message matches stay listed, and each
enumeration and derived run must match at least as many inputs as its
floor records.

## Steps

1. Done: `ParseError::Syntax` carries Elixir's structure
   (`errors::SyntaxError`), with a readable `Display`, and parser-compare
   counts the errors whose whole term is Elixir's; `--messages` ranks the
   forms that differ.
2. Done: `lalr/erl_print.rs` adapts `yecctoken2string/1` and the
   `io_lib` writing and `io_lib_pretty` layout `~tp` uses, and its float
   writer (`lalr/erl_print/float/`) adapts OTP's Ryu `d2s.c` and the STL
   `to_chars.h` it includes, under their licenses (owner policy: carry
   the license of any code we adapt). OTP documents the choice of
   notation, but where a float lies exactly between two shortest
   candidates its output follows Ryu's own tie detection, which only the
   code shows. The parserTokenText check compares the printer with OTP
   on every token Elixir's tokenizer produces for the corpus and on edge
   cases, among them random doubles, powers of two, ties in both
   notations and every path through Ryu's rounding: 2,098,662 terms,
   47,724 of them holding floats, none differing. It also regenerates the
   Ryu tables from pinned OTP and fails when they differ.
3. Done: `lalr/messages.rs` holds the grammar's `return_error/3` and
   `return_error_with_meta/3` messages and tokens as Elixir writes them,
   and the tokenizer's `invalid_do_error/1` for `do:`. No grammar error in
   the corpus differs; 109 of the 222 rejections match whole.
4. Done: the tokenizer reports each error with Elixir's message, token
   and metadata: the missing terminators' delimiters and end, the
   mismatched delimiters' eight keys, and the hints Elixir draws from
   indentation for an `end` or a `do` that lacks its pair. The wording
   lives in `lexer/messages.rs`, adapted from the three Elixir files above
   under their Apache 2.0 notice; the tokenizer itself, which decides
   which error applies and where, stays ExNative's own code. The
   upstreamNotices check fails when a Rust file holds a phrase of those
   files' string literals without being listed as adapted from it. Every
   corpus rejection now matches whole: 228 of 228 in both option sets.
5. Done: the floors. parserComparison requires the corpus rejections to
   stay worded (`tests/parser/worded-SET.txt`, parser-compare `--worded`),
   and parserEnumeration holds each enumeration and derived run to
   `tests/parser/enumeration-worded.txt` (`--worded-at-least`). Every
   rejected input matches whole: 228 corpus files and 7,667,504
   enumerated and derived inputs in each option set. The enumeration
   found the last difference: after a `.`, `fn` names a call, so `. fn do`
   opens a block whose `end` is missing rather than putting `do` after the
   keyword `fn`. Floats in a token stay open as step 2 describes.
