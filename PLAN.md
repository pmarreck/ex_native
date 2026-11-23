# PLAN

Evidence and gate status live in [the compatibility matrix](docs/compatibility.md).

## M0

- [ ] Lock and qualify the linux-amd64 Nix toolchain and bootstrap test entry point.
- [ ] Verify explicit Rust tail transfers, incompatible signatures, and the bounded-stack dispatcher.
- [ ] Verify Elixir capture of lexical expansion, generated definitions, hygiene, and source metadata.
- [ ] Build isolated generated application packages and verify dependency exclusions against positive controls and a handwritten size baseline.
- [ ] Record M0 results and architecture decisions for frontend capture, errors, actor root lifecycle, and regex.

## M1

- [ ] Test and implement the hello-world native slice after the M0 prerequisites pass.
