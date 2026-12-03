---
description: "Reproduce compiler watchdog failures at a fixed CPU quota and measure repeated frontend startup work before changing a production or test deadline."
datetime: 2026-12-02T23:15:00-05:00 # EST
tags: [memory, exnative, nix, compiler, elixir, watchdog, testing, reliability]
---

Run the original command through its existing deadline wrapper, with the same
fixture, inputs, and assertions. Pin the local diagnostic comparison to the same
CPUs and quota. Record the elapsed time, CPU use, and complete diagnostic.

An Elixir frontend that recompiles its own modules on every command consumes
CPU before it can examine the user's program. Precompile the fixed frontend
modules with the pinned Nix toolchain. Keep the normal script entry points for
both the packaged compiler and the relocatable source frontend.

The `m5FixedSegments` regression at `0cc7407` illustrates the procedure.
Evidence and the original reproducer live in
`docs/local/erlang-stdlib/shared-next-slice-qualification/`.
