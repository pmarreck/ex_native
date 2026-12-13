---
description: "Lexer state that a token updates when it completes, such as whether the previous token was a dot, is still the outer context's while a nested scanner runs inside that token (an interpolation's code), so reset it where Elixir tokenizes afresh, and probe the nested forms."
datetime: 2026-12-13T03:46:26-05:00 # EST
tags: [parser, lexer, tokenizer, interpolation, state, after-dot, elixir, oracle, mutation-seeds]
---
Character mutation seed 765 (2026-12-13) found `a."b#{"`: both parsers
reject it at the inner quote, but ours said "for function name" where
Elixir says "for string". The tokenizer's `after_dot` flag is set once
a token is complete, so while it read the quoted name after `.` the
interpolation's code began as if a dot came before it: its first quote
opened another function name, and `<<` became an operator named after
the dot (`a."b#{<<x>>}"` was rejected at the wrong place). Elixir's
elixir_interpolation tokenizes the code with a fresh tokenizer.

When fixing one such leak, list every flag the scanner keeps across
tokens (here after_dot, indentation, the forbidden-character mark, the
comment flag) and probe each nested form against the oracle with
`exn parse FILE --compare` in both option sets: a quoted name, a
single-quoted name, a quoted atom after a dot, nested interpolation.
Errors that come after the text closes (interpolation is not allowed
in a call name) hide the leak, so the probes that find it leave the
inner text open. After the fix, 16 such probes of the other flags
(indentation before a mismatched closer, a comment in the code, a
bidirectional control character, sigils, nested quoted atoms and names,
a dot ending the code) matched Elixir: only after_dot had leaked.
