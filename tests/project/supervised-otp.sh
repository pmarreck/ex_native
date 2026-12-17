#!/usr/bin/env bash
# A Mix application and its dependency run the same job servers on BEAM and natively.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)

project=$work/supervised
cp -r --no-preserve=mode,ownership "$fixtures/supervised-application" "$project" || exit
run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry NativeOtpFixture.main/0 --diagnostics json --out-dir "$work/supervised-application"
check_json 'all(.[]; .severity != "error")'
report=$work/supervised-application/reachability.json
jq -e '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("ExNative.RuntimeConfig.load/0") and has("NativeOtpFixture.Worker.init/1") and
        has("NativeOtpFixture.Worker.handle_call/3") and has("NativeOtpFixture.Worker.handle_cast/2") and
        has("NativeOtpFixture.Application.start/2") and has("NativeOtpFixture.Dependency.Application.start/2"))
' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete supervised application provenance'; }

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
    -e 'Logger.configure(level: :none); NativeOtpFixture.main()'
expect_bytes "$stdout" $'dependency started\napplication started\n{:ok, [:native_otp_dep, :native_otp_fixture]}\n{:ok, []}\n{17, 1}\n{17, 1}\nfirst failed\ntrue\n{17, 2}\ntrue\n{17, 1}\n'
cp "$stdout" "$work/supervised-application.beam.out" || exit
popd >/dev/null || exit

build_generated supervised-application CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
for workers in 1 2; do
    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$work/supervised-application/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/supervised-application.beam.out" "$stdout" || die "supervised application differs with $workers workers"
    grep -Fqx 'GenServer :job_first terminating' "$stderr" || die 'missing named crash report'
    grep -Fqx '** (stop) :test_job_failure' "$stderr" || die 'missing crash reason'
    cp "$stdout" "$work/supervised-application-$workers.native.out" || exit
done

# A real stock macro in the configuration script must appear in provenance.
control=$work/supervised-control
cp -r --no-preserve=mode,ownership "$fixtures/supervised-application" "$control" || exit
# The fixture's configuration script with a stock macro added.
cat > "$control/config/runtime.exs" <<'EXS' || exit
import Config, warn: false

config :native_otp_fixture, limit: 17

if System.get_env("EXN_CONFIG_CONTROL") do
  config :native_otp_fixture, limit: 17
end
EXS
run 0 env MIX_BUILD_PATH="$work/control-mix" "$EXN_MIX_CONTROL" emit-rust "$control" --actor \
    --entry NativeOtpFixture.main/0 --diagnostics json --out-dir "$work/supervised-macro-control"
check_json 'all(.[]; .severity != "error")'
jq -e '.original_macro_expansions["ExNative.RuntimeConfig.script/0"]["Kernel.if/2"] == 1' \
    "$work/supervised-macro-control/reachability.json" >/dev/null || die 'missing original macro in provenance control'

finish_part 'The supervised application, overlapping sibling service and provenance matched pinned BEAM'
