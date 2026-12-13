---
description: "Run from a gitignored dev tree inside the repository, git apply ignores the patch's paths (outside that subdirectory) and exits 0; apply to a private index with GIT_INDEX_FILE and git apply --cached --3way instead."
datetime: 2026-12-13T09:33:33-05:00 # EST
tags: [git, git-apply, patch, dev-tree, index, plumbing, silent-failure, worktree]
---
git apply treats a patch's paths as relative to the repository's top and,
when run from a subdirectory, skips every path outside that subdirectory
"as if they were not mentioned", then exits 0. A dev tree checked out
under a gitignored directory of the repository is such a subdirectory, so
`cd DEV/source-tree && git apply PATCH` printed success and changed
nothing; the next snapshot equaled its base. It did not touch the
primary checkout either, but only because of the same rule.

To carry a change from one staged tree onto another, apply it to the
index instead, from the repository root:

    GIT_INDEX_FILE=DEV/index git read-tree BASE_TREE
    GIT_INDEX_FILE=DEV/index git apply --cached --3way CHANGE.diff
    GIT_INDEX_FILE=DEV/index git write-tree
    GIT_INDEX_FILE=DEV/index git checkout-index --all -f --prefix=DEV/source-tree/

`--3way` resolves hunks whose context moved, using the blobs earlier
snapshots wrote. `checkout-index` needs `-f` to replace files already
there. Compare the new tree's diff against the change's own diffstat.
