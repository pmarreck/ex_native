#!/usr/bin/env bash
# Match the pinned controller's startup and root exit rules for all modes.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev ERL_CRASH_DUMP=/dev/null)

project=$work/modes-project
cp -r --no-preserve=mode,ownership "$fixtures/application-modes" "$project" || exit
run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry ExNativeApplicationModes.main/0 --diagnostics json --out-dir "$work/application-modes"
check_json 'all(.[]; .severity != "error")'
build_generated application-modes CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
binary=$work/application-modes/target/x86_64-unknown-linux-musl/release/exnative-application

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for mode in temporary transient permanent; do
    for input in normal shutdown abnormal tuple_shutdown refuse return_normal exit_normal; do
        case "$mode/$input" in
            temporary/*|transient/normal|transient/exit_normal) status=0 ;;
            *) status=1 ;;
        esac
        case "$input" in
            refuse) event=application_start_failure; beam_reason=refused; native_reason=refused ;;
            return_normal) event=application_start_failure; beam_reason=normal; native_reason=normal ;;
            exit_normal) event=application_start_failure; beam_reason="{'EXIT',normal}"; native_reason=normal ;;
            tuple_shutdown) event=application_terminated; beam_reason='{shutdown,detail}'; native_reason='{:shutdown, :detail}' ;;
            *) event=application_terminated; beam_reason=$input; native_reason=$input ;;
        esac
        beam_out=$work/application-modes-$mode-$input.beam.out
        run "$status" env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
            "$fixtures/application-modes-oracle.exs" "$mode" "$input"
        cp "$stdout" "$beam_out" || exit
        if ((status == 1)); then
            grep -F "$event,exnative_application_modes," "$stderr" | grep -F "$beam_reason" \
                || die "unexpected BEAM exit for $mode/$input"
        fi
        for workers in 1 2; do
            run "$status" env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$binary" "$mode" "$input"
            diff -u "$beam_out" "$stdout" || die "$mode/$input differs with $workers workers"
            if ((status == 0)); then
                expect_bytes "$stderr" ''
            else
                grep -Fx "$event: exnative_application_modes: $native_reason" "$stderr" \
                    || die "unexpected native exit for $mode/$input with $workers workers"
            fi
            cp "$stdout" "$work/application-modes-$mode-$input-$workers.native.out" || exit
        done
    done
done
popd >/dev/null || exit
finish_part 'Pinned BEAM application modes matched for startup and root exits with one and two native workers'
