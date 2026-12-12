---
description: "Search a stage's tracked text and commit messages for machine names and local paths before its verification starts, since a later fix costs a re-verification unless the changed-checks dry run shows no derivation changed."
datetime: 2026-12-11T18:17:17-05:00 # EST
tags: [privacy, machine-names, public-repository, verification, stage, commit-message, changed-checks, dry-run]
---

The repository is public, so tracked files and commit messages carry no
machine names, local paths or personal details. A pilot's commit message,
its plan-context section and a flake comment named the build host; it was
caught only after the stack's five-hour verification had passed.

What made the fix cheap: the verifier's `DRY_RUN=1` mode lists the checks
whose derivations differ from a verified base stage. A comment in
`flake.nix` and a Markdown edit changed none of the 410, so verifying the
edited stage against the verified one only evaluated. An edit to anything
a derivation reads would have meant building again.

So, before starting a verification, search the stage's changed files and
its message for host names and home-directory paths, and describe the
machine generically ("the local build host") where it matters.
