---
description: "Run cargo fmt --check in every touched Cargo workspace and clippy -p on each changed crate before verifying a Rust edit: the Nix builds of the parser and the compiler fail on either, and crates/exnative-syntax and crates/exnative-syntax-tools are separate workspaces."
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

It happened again at 14:31 the same day, this time with no fmt run at
all: a one-line edit shortened a match guard enough that rustfmt wanted
it on one line, and a full verification stopped after 14 minutes on the
compiler's and the parser's `cargo fmt --check`. Before verifying any
Rust edit, run in the dev tree (nix develop on the dev tree, never on the
primary checkout): `cargo fmt --all --check` from the root, the same in
each touched separate workspace, and `cargo clippy -p CRATE --all-targets
-- -D warnings` for each changed crate (a whole-workspace clippy in the
dev shell fails on build-time environment variables, not lints).
