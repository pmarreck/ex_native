#!/usr/bin/env bash
# Compare the user-visible error report before host-specific stack frames.
# Each side starts with source alone. Do not read Mix's compiled modules
# or captured exception data in the Rust build.
set -euo pipefail
export MIX_ENV=dev HOME=$PWD
mkdir "$out"
cp -r --no-preserve=mode,ownership "$1" project
if [[ $2 == oracle ]]; then
  (cd project && mix compile)
fi

for target in native actor; do
  for entry in mismatch no_branch no_clause bad_key bad_env; do
    name="$target-$entry"
    status=0
    case $2 in
      oracle)
        (cd project && mix run --no-start --no-compile -e "ErlangEntrypoint.$entry()") \
          >stdout 2>stderr || status=$?
        ;;
      rust)
        exn emit-rust project "--$target" --entry "ErlangEntrypoint.$entry/0" --out-dir "$name"
        cargo build --manifest-path "$name/Cargo.toml" --offline --frozen
        env -i PATH=/unavailable "$name/target/debug/exnative-application" \
          >stdout 2>stderr || status=$?
        ;;
      *) exit 2 ;;
    esac
    if [[ $status != 1 || -s stdout ]]; then
      cat stdout stderr >&2
      echo "$name expected exit 1 and empty stdout, got exit $status" >&2
      exit 1
    fi
    # Exclude the VM startup encoding warning and platform stack frames.
    sed -E -e '/^warning: the VM is running with native name encoding/d' \
      -e '/^    (\([a-z_][a-z0-9_]* [0-9][^)]*\) |[^ (]+:[0-9]+: )/,$d' \
      -e 's/[[:space:]]+$//' stderr >"$out/$name"
    grep -F '** (' "$out/$name"
  done
done
