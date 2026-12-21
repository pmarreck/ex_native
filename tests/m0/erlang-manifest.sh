#!/usr/bin/env bash
set -euo pipefail
export HOME=$PWD MIX_ENV=dev
mkdir -p project/src "$out"
cp -r --no-preserve=mode,ownership "$1"/{mix.exs,lib} project
cp "$2" project/src/translation_basics.erl
cp "$3" project/src/translation_effects.erl
case $5 in
  oracle)
    cp "$6" verify.exs
    (cd project && mix compile)
    (cd project && mix run --no-start --no-compile ../verify.exs "$4") >reference
    for target in native actor; do cp reference "$out/$target"; done
    ;;
  rust)
    for target in native actor; do
      exn emit-rust project "--$target" --entry NativeManifest.main/0 --out-dir "$target"
      jq -e '.original == {} and .original_macro_expansions == {} and
        .unmeasured_macro_functions == []' "$target/reachability.json"
      RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-L native=$6" build_independent_program "$target"
      env -i PATH=/unavailable "$target/target/debug/exnative-application" >"$out/$target"
    done
    ;;
  *) exit 2 ;;
esac
for target in native actor; do
  test "$(grep -cvE '^(#|$)' "$4")" = "$(wc -l <"$out/$target")"
done
