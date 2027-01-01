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
install -m644 "$linux"/{platform,missing,present,jit-graph,tls-graph} changed/
cat "$linux/graph" "$linux/graph" > changed/graph
expect_rejection 'graphs exactly once' changed "$mac"
jq '.entry = "Other.main/0"' "$linux/graph" > changed/graph
expect_rejection 'graphs exactly once' changed "$mac"
for edit in 'del(.capabilities["binary-copy"])' 'del(.capabilities["mfa-text"])' 'del(.capabilities["typed-list"])'; do
    jq "$edit" "$linux/graph" > changed/graph
    expect_rejection 'missing capability path' changed "$mac"
done
jq '.capabilities["module-availability"] = []' "$linux/graph" > changed/graph
expect_rejection 'invalid capability path from SdkCapabilities.main/0' changed "$mac"
jq '.capabilities["unknown-name"] = ["x"]' "$linux/graph" > changed/graph
expect_rejection 'unknown or duplicate capability' changed "$mac"
cat "$linux/graph" > changed/graph
jq 'del(.capabilities["regex-jit"])' "$linux/jit-graph" > changed/jit-graph
expect_rejection 'missing capability path from SdkJit.main/0: regex-jit' changed "$mac"
jq '.capabilities["regex-jit-fallback"] = ["x"]' "$linux/jit-graph" > changed/jit-graph
expect_rejection 'must not fall back' changed "$mac"
cat "$linux/jit-graph" > changed/jit-graph
jq 'del(.capabilities["tls"])' "$linux/tls-graph" > changed/tls-graph
expect_rejection 'missing capability path from Service.main/0: tls' changed "$mac"
for edit in '.capabilities.tls[0] = "Other.main/0"' '.capabilities.tls[1] = null' \
            '.capabilities.tls[-1] = "gen-server"' '.capabilities.tls = "tls"'; do
    jq "$edit" "$linux/tls-graph" > changed/tls-graph
    expect_rejection 'invalid capability path from Service.main/0' changed "$mac"
done
cat "$linux/tls-graph" > changed/tls-graph
compare_reports changed "$mac" > control.tsv
: > changed/present
expect_rejection 'empty output for present' changed "$mac"
cat "$linux/present" > changed/present
printf 'extra\n' >> changed/missing
expect_rejection 'different output for missing' changed "$mac"
