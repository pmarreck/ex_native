#!/usr/bin/env bash
set -euo pipefail
check=$1
catalog=$2
reference=$3
linux=$4
mac=$5
pending=$6

compare_reports() {
    bash "$check" "$catalog" "$reference" "$pending" "$@"
}

expect_rejection() {
    local reason=$1
    shift
    if compare_reports "$@" > rejected.tsv 2> rejected.log; then
        printf 'Accepted invalid ARM64 evidence from %s\n' "$*" >&2
        exit 1
    fi
    grep -Fq "$reason" rejected.log || { cat rejected.log >&2; exit 1; }
}

compare_reports "$linux" "$mac"
# A new compiler declaration without a witness must fail even if neither
# SDK test happens to call it. The pending list records existing gaps.
cat "$catalog" > extended
echo zzz-unmeasured >> extended
catalog=extended expect_rejection 'ARM64 coverage changed' "$linux" "$mac"
{ cat "$pending"; echo regex-jit; } | LC_ALL=C sort > stale
pending=stale expect_rejection 'ARM64 coverage changed' "$linux" "$mac"
expect_rejection 'expected two platform reports' "$linux"
expect_rejection 'unexpected platform' "$linux" "$linux"
expect_rejection 'unexpected platform' "$mac" "$mac"
mkdir changed
install -m644 "$linux"/{platform,missing,present,jit-graph} changed/
cat "$linux/graph" "$linux/graph" > changed/graph
expect_rejection 'graphs exactly once' changed "$mac"
jq '.entry = "Other.main/0"' "$linux/graph" > changed/graph
expect_rejection 'graphs exactly once' changed "$mac"
for edit in 'del(.capabilities["mfa-text"])' '.capabilities["module-availability"] = []'; do
    jq "$edit" "$linux/graph" > changed/graph
    expect_rejection 'missing capability path' changed "$mac"
done
jq '.capabilities["unknown-name"] = ["x"]' "$linux/graph" > changed/graph
expect_rejection 'unknown or duplicate capability' changed "$mac"
cat "$linux/graph" > changed/graph
jq 'del(.capabilities["regex-jit"])' "$linux/jit-graph" > changed/jit-graph
expect_rejection 'expected regex-jit' changed "$mac"
jq '.capabilities["regex-jit-fallback"] = ["x"]' "$linux/jit-graph" > changed/jit-graph
expect_rejection 'must not fall back' changed "$mac"
cat "$linux/jit-graph" > changed/jit-graph
compare_reports changed "$mac" > control.tsv
: > changed/present
expect_rejection 'empty output for present' changed "$mac"
cat "$linux/present" > changed/present
printf 'extra\n' >> changed/missing
expect_rejection 'different output for missing' changed "$mac"
