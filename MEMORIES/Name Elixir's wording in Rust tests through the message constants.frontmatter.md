---
description: "The upstreamNotices check flags every Rust file holding a phrase of 32 or more characters from Elixir's tokenizer source, tests included, so a test names Elixir's message through the lexer's constants."
datetime: 2026-12-12T07:20:55-05:00 # EST
tags: [notices, upstream, license, spdx, elixir, wording, messages, constants, tests, lexer]
---
tests/notices/check.sh extracts the phrases of Elixir's tokenizer and
interpolation sources (string literals of at least 32 characters and five
spaces) and fails on any scanned Rust file that holds one without being
listed in tests/notices/adapted.txt with Elixir's notice. A lexer test that
spelled out "atom length must be less than system limit: " failed the check
in a full verification, which no focused parser check had run. The test now
writes `ATOM_LENGTH` (`use super::messages::{ATOM_ENCODING, ATOM_LENGTH}`),
as lexer/limits_tests.rs already did. The corpus cases compare the words
themselves with pinned Elixir, so the constant costs no independence.
