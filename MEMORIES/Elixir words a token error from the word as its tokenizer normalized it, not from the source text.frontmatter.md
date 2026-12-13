---
description: "Elixir's tokenizer errors name characters and tokens from the word after String.Tokenizer's NFC and substitutions, so an error built from the raw source text misnames decomposed input."
datetime: 2026-12-13T09:28:20-05:00 # EST
tags: [parser, tokenizer, unicode, nfc, normalization, errors, wording, alias, mutation-sweep]
---
String.Tokenizer puts any identifier or alias that is not all ASCII letters
in NFC (after its own character substitutions, such as MICRO SIGN) before
elixir_tokenizer inspects it. tokenize_alias then names the first
character below `A` or beyond ASCII in that normalized list, and reports
the normalized text as the error's token. For `I` + U+0323 + U+0307 it
names Ị (U+1ECA), and for `e` + U+0301, é. The ExNative tokenizer built
the error from the source text and named the combining mark instead.
Character mutation seed 1064 found it when a mutated quote exposed a
decomposed string's contents as code.

When wording a tokenizer error, read the scanner's normalized word
(`Word.name`), which is Elixir's `Unencoded`, not the source slice. A
reject case holding decomposed characters is the quickest probe.
