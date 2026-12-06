#!/usr/bin/env bash
# Compare synchronous stop and restart under both public spellings.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
project=$work/stop-project
cp -r --no-preserve=mode,ownership "$fixtures/application-stop" "$project" || exit

for entry in main unknown; do
    run 0 env MIX_BUILD_PATH="$work/native-mix-$entry" exnative emit-rust "$project" --actor \
        --entry "NativeApplicationStop.$entry/0" --diagnostics json --out-dir "$work/$entry"
    check_json 'all(.[]; .severity != "error")'
    report=$work/$entry/reachability.json
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("Application.stop/1"))' "$report" >/dev/null ||
        { cat "$report" >&2; die 'application stop used original code'; }
    build_generated "$entry" CARGO_HOME="$work/cargo-actor" \
        CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
done
jq -e '(.adapters | has("application.stop/1") and has("Application.ensure_all_started/2")) and
    (.functions | has("NativeApplicationStop.App.start/2"))' "$work/main/reachability.json" >/dev/null ||
    die 'incomplete application start and stop provenance'

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for workers in 1 2 4; do
    for entry in main unknown; do
        run 0 env MIX_BUILD_PATH="$work/beam-mix" "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
            mix run --no-start --no-compile -e "Logger.configure(level: :none); NativeApplicationStop.$entry()"
        expect_bytes "$stderr" ''
        if [[ $entry == main ]]; then
            expect_bytes "$stdout" $'{:error, {:not_started, :native_application_stop}}\n{:error, {:not_started, :unknown_native_application}}\n{:ok, [:native_application_stop]}\n:ok\nfalse\nnil\n:shutdown\n{:ok, [:native_application_stop]}\n:ok\nfalse\nnil\n:shutdown\ntrue\n{:error, {:not_started, :native_application_stop}}\n17\ncompleted\n'
        else
            expect_bytes "$stdout" $'{:error, {:not_started, :unknown_native_application}}\n'
        fi
        cp "$stdout" "$work/$entry-$workers.beam.out" || exit

        run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
            "$work/$entry/target/x86_64-unknown-linux-musl/release/exnative-application"
        expect_bytes "$stderr" ''
        diff -u "$work/$entry-$workers.beam.out" "$stdout" ||
            die "application $entry differs with $workers workers"
        cp "$stdout" "$work/$entry-$workers.native.out" || exit
    done
done
popd >/dev/null || exit

finish_part 'Application stop and restart matched pinned OTP'
