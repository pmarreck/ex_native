# Rust linting

The pinned toolchain had only rustfmt; the suite ran `cargo fmt --check`
and no linter (found 2026-11-27, when an attempted Clippy run failed with
"no such command"). Adding the `clippy` component of the same nightly
gives a baseline of 200 warnings on the compiler crate with
`--all-targets`:

| Count | Lint | Cause |
|---|---|---|
| 177 | `result_large_err` | `Diagnostic` is 208 to 216 bytes and is the error of most `Result`s; boxing it fixes all of them and stops copying it on every return |
| 9 | `needless_borrow` | mechanical |
| 7 | `too_many_arguments` | functions with 8 to 10 parameters |
| 2 | `large_enum_variant` | one enum reaches 496 bytes through one variant |
| 5 | style and dead code | two are also rustc warnings |

Plan, in order:

1. Clear the baseline, then run `cargo clippy --all-targets -- -D warnings`
   in the compiler check beside `cargo fmt --check`. Allowances go in a
   `[lints]` table with a reason each.
2. Enforce [decision 0008](../decisions/0008-unsafe-code.md) with the same
   table: deny `unsafe_code` outside allowed runtime modules and require
   `clippy::undocumented_unsafe_blocks` comments where it is allowed.
3. Run the unsafe side of each runtime alternative's tests under Miri, a
   nightly component that detects undefined behavior.
4. Report Clippy findings on the generated Rust of the test corpus, as a
   measure of emitter quality rather than a gate.
5. Defer cargo-deny or cargo-audit: new tools whose advisory database
   would have to be a pinned Nix input.
