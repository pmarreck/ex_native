---
description: "With ca-derivations, Nix builds a content-addressed derivation resolved, its inputs' outputs in place of their derivations, so build logs name another derivation path and output placeholder than evaluation gave; match builds by name or by environment without out."
datetime: 2026-12-13T02:47:35-05:00 # EST
tags: [nix, ca-derivations, content-addressed, early-cutoff, resolved-derivation, build-log, internal-json, derivation-path]
---
Nix 2.35.6, 2026-12-13, fixture controls for a frontend-only early cutoff
measurement: a floating content-addressed derivation whose inputs are
other derivations is resolved before it is built. The internal-json log's
build activity (type 105) names the resolved derivation, whose path
differs from the one `nix eval ... drvPath` gave, and whose `env.out`
placeholder differs too. A judge that looked for the evaluated paths in
the log found no generation step built, though each had run.

Match a built derivation to its step by its name (as a counting summary
does) or, to tell steps of one name apart, by its `env` without `out`,
requiring exactly one match. A downstream derivation that consumes a
content-addressed output is resolved too: match it by the output path
among its `inputs.srcs`. Output paths (`nix path-info drv^out`) resolve
through realisations and compare across builds as expected.
