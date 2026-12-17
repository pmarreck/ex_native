# Focused checks during development and the full suite before pushing

## Development workflow as of 2026-12-16

Use focused unit and integration checks on each change. Keep evidence
for each tested tree. Run the complete local `./test` once on the combined
tree before pushing a batch of commits. A change to that tree invalidates
the result. The push gate and CI still verify the exact pushed commit.
This supersedes the parser-only limit on focused development checks.

## Original parser-only decision, 2026-12-06

A commit that changes only ExNative's own parser (`crates/exnative-syntax`)
and its test inputs (`tests/parser`) is verified by the checks its change can
affect, not by the full `./test` (owner decision, 2026-12-06). The parser
stays outside the compiler's sources, so such a commit leaves nearly every
check's derivation unchanged, and an unchanged derivation is the same build
as one that already passed.

The verification compares the commit's tree with a base tree that passed the
canonical `./test`, or passed this verification against such a base. It
evaluates every required check in `.push-checks` and every host check that
`./test` runs with `nix run` in both trees. It builds each required check
whose derivation differs or is new, and runs each host check whose package
derivation differs. The commit lands only when all of them pass. The receipt
records the base receipt, both trees, the changed checks and their logs.

This is as strong as the full run for every Nix check. A host check also
depends on the machine that runs it, which neither the full run nor this
verification pins, so an unchanged host check is not rerun.

When it was adopted, two controls showed the comparison separating the cases.
A parser-only stage against its base changed exactly the ten parser checks of
385 required checks, and none of the five host checks. The same tree with one
comment added to the compiler's source changed 372 required checks and all
five host checks.

The push gate still verifies every required check for the pushed commit, and
CI still tests the exact pushed commit; for a parser-only commit both find the
unchanged checks already built.
