#!/usr/bin/env bash
# Compare source stack frames retained by actor catch expressions.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/actor-caught-stacktrace/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeCaughtStacktrace.main()'
expect_bytes "$stderr" ''
[[ $(tail -n 1 "$stdout") == completed ]] || die 'incomplete BEAM caught stacktrace reference'
cp "$stdout" "$work/reference.out" || exit

run 0 exnative emit-rust "$fixture" --actor --entry NativeCaughtStacktrace.main/0     --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []'     "$report" >/dev/null || { cat "$report" >&2; die 'incomplete independent stacktrace check'; }
build_generated actor CARGO_HOME="$work/cargo-actor"     CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/reference.out" "$stdout" || die 'native caught source stacktrace differs from BEAM'
finish_part 'Pinned BEAM caught source stackframes matched in the native actor target'
