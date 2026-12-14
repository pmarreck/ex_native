---
description: "nix build path:DIR copies the whole directory, gitignored files included, so use the git flake (.#attr) on the primary checkout and path: only on dev trees."
datetime: 2026-12-14T08:42:20-05:00 # EST
tags: [nix, flakes, path-flake, gitignore, privacy, store, dev-tree]
---
A `path:` flake reference hashes and copies everything under the directory,
ignoring .gitignore. On the primary checkout that includes the gitignored
local notes directory: the copy failed on a sealed subdirectory, and had it
succeeded it would have put private notes in the store. The git flake
(`.#attr`) copies only tracked files. Dev trees made with
`git checkout-index` hold only tracked files, so `path:` is safe there and
is how a dev tree's uncommitted edits get built.
