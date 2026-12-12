---
description: "crates/exnative-syntax and crates/exnative-syntax-tools are separate Cargo workspaces: cargo fmt in one leaves the other unformatted, and the Nix build of the parser fails on cargo fmt --check."
datetime: 2026-12-12T03:24:34-05:00 # EST
tags: [rust, cargo, rustfmt, fmt, workspace, parser, nix, build]
---
The parser (crates/exnative-syntax) and its test tools
(crates/exnative-syntax-tools) each declare `[workspace]` in their own
Cargo.toml, so the compiler can link the parser as a path dependency. A
`cargo fmt` run in the tools crate builds the parser as a dependency but
formats only the tools; edits to the parser stay unformatted.

The Nix derivation of the parser runs `cargo fmt --check` and fails with
the diff, which costs a round of focused builds (2026-12-12). Run
`cargo fmt` in each crate the change touches, or check both:

    (cd crates/exnative-syntax && cargo fmt --check)
    (cd crates/exnative-syntax-tools && cargo fmt --check)
