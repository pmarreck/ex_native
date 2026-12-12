# ExNative's project contract

This file adds to the shared agent contract (`AGENTS.md`, a link to the
fleet's shared contract, and the guidance it loads); it replaces none of
it. Every rule of the shared contract applies here unchanged, except the
one narrow exception below, which the owner approved for this project
alone. Where this file and the shared contract disagree on anything else,
the shared contract wins.

## Exception: the parser-only push tier

Approved by the owner on 2026-12-11 (plan item
`01a2624f63367deeb28151751351f769`, in `docs/PLAN_LOG.md`).

**Not in force yet.** Until all of the following hold, every push is
verified as the shared contract requires, by the full required suite:

1. the shared push gate (`git-push-evidence`, owned by the fleet's
   dotfiles) enforces this tier as written here;
2. CI shows that a full run of the required suite completes on an exact
   pushed commit, and that its result can be queried;
3. the shared contract's index names this exception, so that readers of
   either file see both rules.

When it is in force, a push whose every change since the last commit
with full evidence lies under the paths below may be verified by the
checks below alone, in both configurations. CI then runs the full
required suite on the exact pushed commit. A failed, missing or
unavailable full CI result for one such push blocks the next push,
whatever it changes. A change the gate cannot show is confined to these
paths takes the full rule.

### Paths

A change is confined to the parser when every path it adds, changes or
removes is under one of:

- `crates/exnative-syntax/`
- `crates/exnative-syntax-tools/`
- `tests/parser/`

Anything else, `flake.nix`, `Cargo.lock` and the compiler's other crates
among it, takes the full rule. Documentation alone keeps the shared
contract's own rule for it.

### Checks

Each of these, under `checks.x86_64-linux.`, and each again with the
prefix `preferSafe-`, 30 in all:

- `parserOracle`
- `parserComparison`
- `parserScriptCorpus`
- `parserAliases`
- `parserAliasJoin`
- `parserMutations`
- `parserEnumeration`
- `parserReductions`
- `parserTokenizerCoverage`
- `parserNormalization`
- `parserTokenText`
- `parserExnParse`
- `parserTables`
- `frontendParser`
- `projectScheduler`

A new parser check joins this list in the commit that declares it in
`.push-checks`.
