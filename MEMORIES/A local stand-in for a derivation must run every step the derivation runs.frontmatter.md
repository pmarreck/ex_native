---
description: "A local helper that replaces a Nix derivation's run must run each of its steps, or a change to the data's shape passes locally and fails in the derivation."
datetime: 2026-12-13T12:46:09-05:00 # EST
tags: [testing, verification, nix, derivation, oracle, recordings, local-loop, expander]
---

The expander's recordings gained a second shape, a rejected program's
`{:rejected, errors, raised}`, beside the list of modules a program
compiles to. Locally, recordings were made with a helper that ran the
oracle's `program` and `reject` modes and the comparison, and all of it
passed. The oracle derivation also runs `oracle.exs summary` over every
recording, which enumerated the new tuple as a list and raised; that
surfaced only in the full stack verification, an hour into it, and the
fix had to be carried into six frozen stages.

When a change alters what a derivation's steps read, run that derivation
itself (or every one of its steps, summary and controls included) before
staging the change. A helper that reproduces only the steps one is
working on is a partial check, and should say so in its usage.
