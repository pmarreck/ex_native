#!/usr/bin/env bash
# Public GenServer lifecycle checked with pinned Elixir and OTP.
source "$2/common.sh" "$@" || exit

check_case() {
    local name=$1 module=$2 mode=$3
    local source=$fixtures/gen-server/$name.ex
    local target=$work/gen-server-$name
    local beam_output=$work/$name.beam.out
    local native=$target/target/x86_64-unknown-linux-musl/release/exnative-application

    run 0 exnative emit-rust "$source" --actor --entry "$module.main/0" \
        --diagnostics json --out-dir "$target"
    check_json 'all(.[]; .severity != "error")'
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
        "$target/reachability.json" >/dev/null || die "$name provenance is incomplete"

    run 0 elixir -r "$source" -e "Logger.configure(level: :none); $module.main()"
    cp "$stdout" "$beam_output" || exit
    if [[ $mode == crash ]]; then
        run 0 elixir -r "$source" -e "$module.main(); Logger.flush()"
        sed -nE 's/^.*\[error\] (GenServer .* terminating)$/\1/p; /^\*\* \(stop\) /p; /^    /p; /^Last message: /p; /^State: /p' \
            "$stdout" > "$work/$name.report" || exit
        sed -E "s|$source|crash-report.ex|; s|\(stdlib [0-9.]+\)|(stdlib VERSION)|" \
            "$work/$name.report" > "$work/$name.report.normalized" || exit
        expect_bytes "$work/$name.report.normalized" $'GenServer :native_service terminating\n** (stop) :test_job_failure\n    crash-report.ex:7: NativeGenServerService.Worker.handle_cast/2\n    (stdlib VERSION) gen_server.erl:2460: :gen_server.try_handle_cast/3\n    (stdlib VERSION) gen_server.erl:2418: :gen_server.handle_msg/3\n    (stdlib VERSION) proc_lib.erl:333: :proc_lib.init_p_do_apply/3\nLast message: {:"$gen_cast", :fail}\nState: 12\n'
    fi

    build_generated "gen-server-$name" CARGO_HOME="$work/cargo-actor" \
        CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    local workers
    for workers in 1 2; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$native"
        diff -u "$beam_output" "$stdout" || die "$name differs from BEAM with $workers workers"
        if [[ $mode == crash ]]; then
            diff -u "$work/$name.report" "$stderr" || die 'GenServer crash report differs from BEAM'
        else
            expect_bytes "$stderr" ''
        fi
        cp "$stdout" "$work/gen-server-$name-$workers.native.out" || exit
    done
}

check_case startup NativeGenServerStartup quiet
check_case deferred NativeGenServerRequests quiet
check_case actions NativeGenServerActions quiet
check_case termination NativeGenServerTermination quiet
check_case reply-layout GenServerReplyLayout quiet
check_case crash-report NativeGenServerService crash

finish_part 'Public GenServer lifecycle and crash report match pinned BEAM with one and two native workers'
