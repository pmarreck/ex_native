#!/usr/bin/env bash
# Compare nested, improper, malformed, and invalid chardata written through
# StringIO devices with pinned BEAM: replies, raised errors, and contents.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/string-io-chardata/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'StringIoChardataOracle.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 50 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete StringIO chardata reference'
cp "$stdout" "$work/string-io-chardata.beam.out" || exit

run 0 exnative emit-rust "$fixture" --actor --entry StringIoChardataOracle.main/0 \
    --diagnostics json --out-dir "$work/string-io-chardata"
check_json 'all(.[]; .severity != "error")'
report=$work/string-io-chardata/reachability.json
jq -e '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("StringIO.open/1") and has("StringIO.open/2") and has("StringIO.contents/1"))
' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete StringIO chardata provenance'; }

build_generated string-io-chardata CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
for workers in 1 2 4; do
    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$work/string-io-chardata/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/string-io-chardata.beam.out" "$stdout" || die "StringIO chardata differs with $workers workers"
    expect_bytes "$stderr" ''
done

finish_part 'StringIO chardata writes matched pinned BEAM in the native actor runtime'
