#!/usr/bin/env bash
# A caller can stop waiting before the application controller applies its update.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)

project=$work/deadline-project
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$project" || exit
cp "$fixtures/environment-deadlines/env_deadlines.ex" "$project/lib/" || exit
cp "$fixtures/environment-deadlines/env_runtime_options.ex" "$project/lib/" || exit
cp "$fixtures/environment-deadlines/deadline_boundary.ex" "$project/lib/" || exit
pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for target in native actor; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
        -e "EnvDeadlines.$target()"
    expect_bytes "$stderr" ''
    [[ $(tail -n 1 "$stdout") == complete ]] || die "BEAM deadline fixture stopped early in $target"
    cp "$stdout" "$work/$target.beam.out" || exit
done
popd >/dev/null || exit

for target in native actor; do
    cargo_home=$work/cargo
    [[ $target != actor ]] || cargo_home=$work/cargo-actor
    run 0 env MIX_BUILD_PATH="$work/$target-mix" exnative emit-rust "$project" "--$target" \
        --entry "EnvDeadlines.$target/0" --diagnostics json --out-dir "$work/deadline-$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/deadline-$target/reachability.json
    jq -e --arg target "$target" '
        .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("application.set_env/2") and has("Application.put_env/4") and
            has("application.unset_env/3") and ($target == "native" or (
                has("application.set_env/4") and has("Application.put_all_env/2") and
                has("Application.delete_env/3") and has("sys.suspend/1") and has("sys.resume/1") and
                has("Application.unload/1") and has("Application.ensure_all_started/1"))))
    ' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete application deadline provenance'; }
    build_generated "deadline-$target" CARGO_HOME="$cargo_home"
    for workers in 1 2 4; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
            "$work/deadline-$target/target/x86_64-unknown-linux-musl/release/exnative-application"
        diff -u "$work/$target.beam.out" "$stdout" || die "$target application deadline differs with $workers workers"
        expect_bytes "$stderr" ''
        cp "$stdout" "$work/deadline-$target-$workers.native.out" || exit
    done
done

for target in native actor; do
    cargo_home=$work/cargo
    cases=(persistent transient)
    if [[ $target == actor ]]; then
        cargo_home=$work/cargo-actor
        cases=(immediate finite)
    fi
    run 0 env MIX_BUILD_PATH="$work/runtime-options-$target-mix" exnative emit-rust "$project" "--$target" \
        --entry "EnvRuntimeOptions.$target/0" --diagnostics json --out-dir "$work/runtime-options-$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/runtime-options-$target/reachability.json
    jq -e --arg target "$target" '
        .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.functions | has("proplists.get_value/3")) and
        (.adapters | has("Application.put_env/4") and has("application.unset_env/3") and
          (if $target == "actor" then has("application.set_env/4") and has("Application.put_all_env/2")
           else has("application.set_env/2") and has("Application.delete_env/3") end))
    ' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete runtime option provenance'; }
    build_generated "runtime-options-$target" CARGO_HOME="$cargo_home"
    for name in "${cases[@]}"; do
        case "$name" in
            persistent) args=(infinity persist) ;;
            transient) args=(5000 transient) ;;
            immediate) args=(0) ;;
            finite) args=(5) ;;
        esac
        pushd "$project" >/dev/null || exit
        run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
            -e "EnvRuntimeOptions.$target()" -- "${args[@]}"
        popd >/dev/null || exit
        expect_bytes "$stderr" ''
        [[ $(tail -n 1 "$stdout") == complete ]] || die "BEAM option fixture stopped early in $name"
        cp "$stdout" "$work/$name.beam.out" || exit
        for workers in 1 2 4; do
            run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
                "$work/runtime-options-$target/target/x86_64-unknown-linux-musl/release/exnative-application" "${args[@]}"
            diff -u "$work/$name.beam.out" "$stdout" || die "$name application options differ with $workers workers"
            expect_bytes "$stderr" ''
            cp "$stdout" "$work/$name-$workers.native.out" || exit
        done
    done
done

run 0 env MIX_BUILD_PATH="$work/deadline-boundary-mix" exnative emit-rust "$project" --actor \
    --entry EnvironmentDeadlineBoundary.main/0 --diagnostics json --out-dir "$work/deadline-boundary"
check_json 'all(.[]; .severity != "error")'
report=$work/deadline-boundary/reachability.json
jq -e '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("proplists.get_value/3")) and
    (.capabilities | has("process-aliases") and has("application-environment-controller"))
' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete deadline boundary provenance'; }
build_generated deadline-boundary CARGO_HOME="$work/cargo-actor"
different=0
for term in -1 atom 4294967296 18446744073709551616; do
    pushd "$project" >/dev/null || exit
    run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
        -e 'EnvironmentDeadlineBoundary.main()' -- "$term"
    popd >/dev/null || exit
    expect_bytes "$stderr" ''
    [[ $(tail -n 1 "$stdout") == complete ]] || die "BEAM did not report the final deadline observation"
    cp "$stdout" "$work/boundary-$term.beam.out" || exit
    for workers in 1 2 4; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
            "$work/deadline-boundary/target/x86_64-unknown-linux-musl/release/exnative-application" "$term"
        expect_bytes "$stderr" ''
        cp "$stdout" "$work/boundary-$term-$workers.native.out" || exit
        if ! diff -u "$work/boundary-$term.beam.out" "$stdout"; then
            different=1
        fi
    done
done
[[ $different == 0 ]] || die 'application deadline boundaries differ from pinned BEAM'

finish_part 'Pinned BEAM application controller deadlines and queued updates matched'
