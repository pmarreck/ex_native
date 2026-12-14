---
description: "A Nix source fileset written as a directory minus some subdirectories silently takes in each new one, so every change there rebuilds the package; list what the package is built from instead."
datetime: 2026-12-14T10:56:15-05:00 # EST
tags: [nix, fileset, source-filter, verification, rebuild, crates, derivation]
---
The compiler's source was `./crates` minus the parser's table generator and
the parser's check programs. Two crates added later, the macro expander and
its tools, are workspaces of their own that the compiler never builds, yet
they fell inside the set: each expander change gave the compiler a new
derivation, and a changed-checks verification rebuilt 393 of 420 checks
(about five hours) for code no check but the expander's uses.

Listing what the package is built from (its workspace and the crates it
links by path) keeps new directories out by default. Leaving out one it
needs fails its build at once, so the omission cannot pass unnoticed.
Show the fix with an evaluation-only control: an edit outside the list
must leave the package's `drvPath` unchanged, and the same edit on the old
set must change it.
