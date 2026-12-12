---
description: "A derivation output that keeps a parallel tool's event stream, such as cargo's JSON messages, is not reproducible, since independent units finish in either order; store the events sorted when no reader depends on their order."
datetime: 2026-12-12T10:58:55-05:00 # EST
tags: [nix, reproducibility, determinism, cargo, rust, rebuild, evidence, ca-derivations, content-addressed]
---
Every ExNative program derivation kept `cargo-build.jsonl`, cargo's
`--message-format=json` output, in its `evidence` output. Cargo writes
a message as each unit finishes, so crates with no dependency between
them (`cfg_if`, `static_assertions`, `libm`'s build script) came out
in either order: across the stored outputs of programs with the same
dependencies, 487 listed `cfg_if` first and 75 `static_assertions`.
`nix build --rebuild` compares every output and failed with "may not be
deterministic" whenever the order changed, about one rebuild in seven,
though the binary was the same each time. The builder now writes the
messages to a scratch file and stores them with `LC_ALL=C sort`; every
reader selects messages by reason or target.

Before keeping such a stream, check its readers for order and sort it.
To find run-dependent output cheaply, compare the stored outputs of many
derivations that should agree, before rebuilding anything, and keep the
log of every `--rebuild` (with `--keep-failed`, which keeps the
differing output as `.check` for a diff).
