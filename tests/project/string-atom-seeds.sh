#!/usr/bin/env bash
# Compare String.to_existing_atom/1 on atoms that appear only in unreached code
# and an unreferenced module with pinned BEAM after it loads every compiled
# module, as an embedded release does (decision 0011).
source "$2/common.sh" "$@" || exit
fixture=$fixtures/string-atom-seeds/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
# Load every compiled module first, as an embedded release does at boot.
run 0 elixir -pa "$work/reference" -e \
    'Enum.each([StringAtomSeeds, StringAtomSeedsUnreferenced], &Code.ensure_loaded!/1); StringAtomSeeds.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 10 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete string atom seed reference'
cp "$stdout" "$work/string-atom-seeds.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry StringAtomSeeds.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete string atom seed provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/string-atom-seeds.beam.out" "$stdout" || die 'string atom seeds differ from pinned BEAM'
finish_part 'Existing-atom lookups of unreached atoms matched pinned BEAM'
