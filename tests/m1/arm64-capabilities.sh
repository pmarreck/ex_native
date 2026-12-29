#!/usr/bin/env bash
# Compare both paths of SdkCapabilities.main/0 with pinned Elixir.
# The SDK emitted each graph when it built the tested executable. The SDK
# tests separately require the JIT depth probe and shared-handle output.
set -euo pipefail
export LC_ALL=C
reject() {
    printf '%s\n' "$1" >&2
    exit 1
}
test "$#" = 5 || reject 'expected two platform reports'
catalog=$1
reference=$2
pending=$3
shift 3
for platform in linux-arm64 macos-arm64; do
    report=$1
    shift
    printf '%s\n' "$platform" | cmp - "$report/platform" || reject 'unexpected platform'
    for input in missing present; do
        test -s "$reference/$input"
        test -s "$report/$input" || reject "empty output for $input"
        diff -u "$reference/$input" "$report/$input" >&2 || reject "different output for $input"
    done
    jq -ers --rawfile names "$catalog" --rawfile pending "$pending" --arg platform "$platform" '
        if length != 2 or .[0].entry != "SdkCapabilities.main/0" or .[1].entry != "SdkJit.main/0" then
            error("expected the capability and JIT graphs exactly once")
        else . end
        | .[0].capabilities as $paths
        | .[1].capabilities as $jit
        | ($paths + $jit)
        | ($names | split("\n") | map(select(length > 0))) as $catalog
        | ["boolean-strict", "mfa-text", "module-availability",
           "rescue-protocol-undefined-error"] as $tested
        | if ($catalog | unique) != $catalog or (keys - $catalog) != [] then
              error("unknown or duplicate capability")
          elif has("regex-jit-fallback") then
              error("ARM64 must not fall back to regex bytecode")
          elif ($jit["regex-jit"] | type != "array" or .[0] != "SdkJit.main/0") then
              error("expected regex-jit from SdkJit.main/0")
          elif ($tested - ($paths | keys)) != [] or
               any($tested[]; ($paths[.] | type != "array" or length == 0 or .[0] != "SdkCapabilities.main/0")) then
              error("missing capability path from entry")
          elif ($catalog - $tested - ["regex-jit","regex-jit-fallback"]) !=
               ($pending | split("\n") | map(select(length > 0))) then
              error("ARM64 coverage changed: verify new capabilities on both hosts and remove verified names from pending")
          else
              $catalog[] as $name
              | [$platform, $name,
                 (if $name == "regex-jit-fallback" then "forbidden"
                  elif $name == "regex-jit" or ($tested | index($name)) != null then "verified"
                  elif has($name) then "reachable"
                  else "unmeasured" end)]
              | @tsv
          end
    ' "$report/graph" "$report/jit-graph"
done
