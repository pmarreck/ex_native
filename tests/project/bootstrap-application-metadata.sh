#!/usr/bin/env bash
# Compare module ownership and versions of the pinned boot applications.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/bootstrap-application-metadata/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeBootstrapApplicationMetadata.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 14 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete boot application metadata reference'
cp "$stdout" "$work/bootstrap.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeBootstrapApplicationMetadata.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("Application.get_application/1") and has("application.get_application/1") and
      has("Application.spec/2") and has("application.get_key/2"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete boot application metadata provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/bootstrap.beam.out" "$stdout" || die 'boot application metadata differs'
cp "$stdout" "$work/native.native.out" || exit
finish_part 'Pinned boot application metadata matched BEAM'
