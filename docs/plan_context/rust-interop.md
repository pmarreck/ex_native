# Direct Rust interoperation

The owner chose to defer this work until ExNative covers the Elixir and Erlang API surface. The static C ABI example in r485 remains available for C-facing libraries.

Build source crates in the generated application's Cargo dependency graph with its pinned Rust toolchain. The compiler should emit ordinary Rust calls from declared Elixir-side types to known crate functions. Pin dependencies and features through the existing Nix and Cargo build. The dependency graph supports `std` crates and lets Rust check types and lifetimes across the calls.

Start with a `std` Cargo dependency that accepts `&[u8]` and returns `Result<Vec<u8>, E>`. Borrow byte-aligned contiguous inputs for the duration of the call. Use the existing binary normalization for unaligned input. Move the returned `Vec<u8>` into ExNative's binary storage so the byte allocation has one owner after the call. Test the error mapping, input lifetime, allocation transfer and build diagnostics. Extend the type mapping only when an API needs it. Elixir lists and Rust vectors, for example, have different representations and can require conversion.

The first user-facing slice is Linux amd64 with declared signatures and local or Nix-vendored dependencies. An initial estimate is one to two engineering days for a proof and four to seven total for that slice. Define panic behavior by application profile and how blocking Rust calls interact with actor workers before exposing the API. Specify `Send` and `Sync` requirements when a Rust value can cross actors or be shared between them.

The C ABI serves separately built binaries and consumers in other languages. Rust's native ABI has no stability guarantee across compiler versions. The direct route uses build-time registration and ordinary Cargo dependencies. [Nix application build](../../nix/application.nix) · [Binary storage](../../crates/exnative-cli/src/runtime/binary.rs) · [Rust ABI reference](https://doc.rust-lang.org/reference/items/external-blocks.html#abi)
