#!/usr/bin/env bash
# Compare both paths of SdkCapabilities.main/0 with pinned Elixir.
# The SDK emitted each graph when it built the tested executable. The SDK
# tests separately require the JIT depth probe, shared-handle output,
# TLS startup assertions and five successful manager replacements.
# Verified means one observed path for the name. The tls path starts the
# provider. A separate loopback test checks handshakes and data transfer.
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
    jq -ern --rawfile names "$catalog" --rawfile pending "$pending" --arg platform "$platform" \
        --slurpfile plain "$report/graph" --slurpfile jit "$report/jit-graph" --slurpfile tls "$report/tls-graph" '
        ($names | split("\n") | map(select(length > 0))) as $catalog
        # Require each path in the executable that exercised it. A path
        # in another report cannot substitute for the runtime assertion.
        | def witness($graphs; $entry; $expected):
          if ($graphs | length) != 1 or $graphs[0].entry != $entry then
              error("expected graphs exactly once for " + $entry)
          else $graphs[0].capabilities end
          | if type != "object" then error("invalid capabilities for " + $entry)
          elif (keys - $catalog) != [] then
              error("unknown or duplicate capability")
          elif has("regex-jit-fallback") then
              error("ARM64 must not fall back to regex bytecode")
          elif ($expected - keys) != [] then
              error("missing capability path from " + $entry + ": " + (($expected - keys) | join(", ")))
          elif any(to_entries[]; .key as $name | .value |
               if type != "array" then true else
                   .[0] != $entry or .[-1] != $name or any(.[]; type != "string" or . == "")
               end) then
              error("invalid capability path from " + $entry)
          else {tested: $expected, reachable: keys} end;
        [witness($plain; "SdkCapabilities.main/0";
            ["argv", "binary-copy", "bit-construction", "bit-segments", "bit-writer", "boolean-strict", "comparison",
             "exception-message", "io-inspection", "mfa-text", "module-availability", "pattern-assignment",
             "regex-captures", "regex-escape", "regex-metadata", "regex-replace", "regex-replace-callback",
             "regex-run-options", "regex-scan", "regex-split", "regex-version",
             "rescue-protocol-undefined-error", "rescue-regex-compile-error", "resource-consumption",
             "sorted-map-inspection", "split-pattern", "stdout", "stream-resource", "structured-inspection",
             "system-information", "try-rescue", "typed-list", "typed-tuple"]),
         witness($jit; "SdkJit.main/0";
            ["actor-context", "actors", "closure", "for-range", "integer-arithmetic", "integer-formatting",
             "regex", "regex-compile", "regex-jit", "selective-receive"]),
         witness($tls; "Service.main/0";
            ["application-env", "application-metadata", "application-start", "supervisor",
             "tls", "type-predicates"])]
        | (map(.tested) | add) as $tested
        | (map(.reachable) | add) as $reachable
        | if ($catalog | unique) != $catalog or ($tested | unique | length) != ($tested | length) then
              error("unknown or duplicate capability")
          elif ($catalog - $tested - ["regex-jit-fallback"]) !=
               ($pending | split("\n") | map(select(length > 0))) then
              error("ARM64 coverage changed: verify new capabilities on both hosts and remove verified names from pending")
          else
              $catalog[] as $name
              | [$platform, $name,
                 (if $name == "regex-jit-fallback" then "forbidden"
                  elif ($tested | index($name)) != null then "verified"
                  elif ($reachable | index($name)) != null then "reachable"
                  else "unmeasured" end)]
              | @tsv
          end
    '
done
