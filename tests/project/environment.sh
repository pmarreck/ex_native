#!/usr/bin/env bash
# The project-loading check, part environment: application environment,
# config/runtime.exs, and sleeping.
# Usage: environment.sh HELPERS FIXTURES OUT VENDOR FRONTEND ACTOR_VENDOR
source "$2/common.sh" "$@" || exit
# The parts after the first ran with MIX_ENV=dev set.
test_env+=(MIX_ENV=dev)

# Application environment: configuration over .app defaults, stores that
# widen a key's layout, absent keys, and preloaded applications.
appenv=$work/appenv
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$appenv" || exit
env_expected=$'"hello"\nnil\n7\n{:ok, [max: 10, min: 1]}\n:error\n{:fast, 3}\n"changed"\nnil\n1\n:auto\n5\n{:error, {:already_loaded, :native_env}}\n{:error, {:already_loaded, :env_helper}}\nEnvHelper\n'
env_missing='** (ArgumentError) could not fetch application environment :never_set for application :native_env because configuration at :never_set was not set'
env_build() {
    local name=$1 cargo_home=$2
    shift 2
    run 0 exnative emit-rust "$appenv" "$@" --diagnostics json --out-dir "$work/$name"
    check_json 'all(.[]; .severity != "error")'
    build_generated "$name" CARGO_HOME="$cargo_home"
}
env_build env-native "$work/cargo" --native
run 0 env -i PATH=/unavailable "$work/env-native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$env_expected"
env_build env-actor "$work/cargo-actor" --actor
run_project_output actor "$work/env-actor/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$env_expected"
env_build env-missing "$work/cargo" --native --entry EnvEntrypoint.missing/0
run 1 env -i PATH=/unavailable "$work/env-missing/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" $'before\n'
grep -Fqx -- "$env_missing" "$stderr" || { cat "$stderr" >&2; die 'native fetch_env! error differs'; }
pushd "$appenv" >/dev/null || exit
run 0 mix compile
run 0 mix run --no-start --no-compile -e 'EnvEntrypoint.main()'
expect_bytes "$stdout" "$env_expected"
run 1 mix run --no-start --no-compile -e 'EnvEntrypoint.missing()'
expect_bytes "$stdout" $'before\n'
grep -Fqx -- "$env_missing" "$stderr" || { cat "$stderr" >&2; die 'reference fetch_env! error differs'; }
popd >/dev/null || exit

# A fresh Mix build captures expansion traces for both the entry and its provider.
calendar_appenv="$work/calendar-appenv"
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$calendar_appenv" || exit
(
    appenv=$calendar_appenv
    env_build env-calendar "$work/cargo" --native --entry EnvEntrypoint.calendar/0
) || exit
report="$work/env-calendar/reachability.json"
jq -e '
  .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
  (.functions | has("DateTime.from_naive/2") and
    has("EnvHelper.time_zone_periods_from_wall_datetime/2"))
' "$report" > /dev/null || {
    jq '{entry, original, original_macro_expansions, unmeasured_macro_functions,
         datetime: .functions["DateTime.from_naive/2"],
         provider: .functions["EnvHelper.time_zone_periods_from_wall_datetime/2"]}' "$report" >&2
    die 'calendar call did not reach the compiled configured provider'
}
calendar_expected=$'{3600, 0, "FXT"}\ncompleted\n'
run 0 env -i PATH=/unavailable "$work/env-calendar/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$calendar_expected"
pushd "$calendar_appenv" >/dev/null || exit
run 0 mix compile
run 0 mix run --no-start --no-compile -e 'EnvEntrypoint.calendar()'
expect_bytes "$stdout" "$calendar_expected"
popd >/dev/null || exit

# Both APIs evaluate the default before reading a configured or missing key.
env_raw_expected=$'{:ok, "hello"}\n:undefined\n:undefined\n:fallback\n"raw"\n"public"\n:fallback\n{:ok, "still evaluated"}\n'
# Fresh fixture copies give each runtime preference a measured Mix compile.
for variant in native actor; do
    raw_appenv="$work/raw-appenv-$variant"
    cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$raw_appenv" || exit
    cargo_home="$work/cargo"
    if [[ $variant == actor ]]; then
        cargo_home="$work/cargo-actor"
    fi
    (
        appenv=$raw_appenv
        env_build "env-raw-$variant" "$cargo_home" "--$variant" --entry EnvEntrypoint.raw/0
    ) || exit
    report="$work/env-raw-$variant/reachability.json"
    jq -e '
      .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
      (.adapters | has("application.get_env/2") and has("application.get_env/3"))
    ' "$report" > /dev/null || {
        jq '{entry, adapters, original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
        die 'raw application environment calls require independent adapters'
    }
    run_project_output "$variant" "$work/env-raw-$variant/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stdout" "$env_raw_expected"
done
pushd "$work/raw-appenv-native" >/dev/null || exit
run 0 mix compile
run 0 mix run --no-start --no-compile -e 'EnvEntrypoint.raw()'
expect_bytes "$stdout" "$env_raw_expected"
popd >/dev/null || exit

# config/runtime.exs runs natively before the entry: environment variables,
# config_env/0, a deep merge with config.exs, a module key, and an
# application outside the project, which is not hydrated.
runtime=$work/env-runtime
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$runtime" || exit
cat > "$runtime/config/runtime.exs" <<'EXS' || exit
import Config

config :native_env,
  greeting: System.get_env("EXN_RUNTIME_GREETING", "runtime"),
  limits: [max: 20]

if config_env() == :dev do
  config :native_env, mode: :runtime_dev
end

if config_target() == :host do
  config :native_env, target: :host
end

port = String.to_integer(System.get_env("EXN_RUNTIME_PORT") || "4000")
config :native_env, NativeEnv.Endpoint, http: [port: port]
config :elixir, time_zone_database: NativeRuntimeTimeZoneDatabase
config :logger, level: :info
EXS
cat > "$runtime/lib/env_entrypoint.ex" <<'EX' || exit
defmodule EnvEntrypoint do
  def main do
    IO.inspect(Application.get_env(:native_env, :greeting))
    IO.inspect(Application.get_env(:native_env, :limits))
    IO.inspect(Application.get_env(:native_env, :mode))
    IO.inspect(Application.get_env(:native_env, :target))
    IO.inspect(Application.get_env(:native_env, NativeEnv.Endpoint))
    IO.inspect(EnvHelper.settings())
    IO.inspect(Calendar.get_time_zone_database())
  end

  def actor_entry do
    main()
    parent = self()
    spawn(fn ->
      greeting = Application.fetch_env!(:native_env, :greeting)
      opts = Process.get({Config, :opts}, :empty)
      send(parent, {:child_configuration, greeting, opts})
    end)

    receive do
      {:child_configuration, greeting, opts} -> IO.inspect({greeting, opts})
    end
  end
end
EX
runtime_expected=$'"runtime"\n[min: 1, max: 20]\n:runtime_dev\n:host\n[http: [port: 4100]]\n{:fast, 3}\nNativeRuntimeTimeZoneDatabase\n'
# This checks runtime configuration against Mix. Compile the generated
# Config and Keyword specializations without LLVM optimization or LTO.
# Other suite checks exercise the shipping optimization profiles.
build_runtime_config() {
    local name=$1
    shift
    build_generated "$name" CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0 "$@"
}
run 0 exnative emit-rust "$runtime" --native --diagnostics json --out-dir "$work/env-runtime-native"
check_json 'all(.[]; .severity != "error")'
# The native environment adapters cut off OTP's application controller and
# distributed process implementations while retaining the runtime config entry.
run 0 env "EXN_ADAPTER_QUERY=$(command -v exnative)" EXN_ADAPTER_TARGET=native \
    elixir "$fixtures/capture_boundary.exs" "$frontend" "$runtime" '' \
    Elixir.EnvEntrypoint,Elixir.ExNative.RuntimeConfig application_controller,global,net_kernel
build_runtime_config env-runtime-native
run 0 env -i PATH=/unavailable EXN_RUNTIME_PORT=4100 \
    "$work/env-runtime-native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$runtime_expected"
pushd "$runtime" >/dev/null || exit
run 0 env -u EXN_RUNTIME_GREETING EXN_RUNTIME_PORT=4100 mix run --no-start --no-compile -e 'EnvEntrypoint.main()'
expect_bytes "$stdout" "$runtime_expected"
popd >/dev/null || exit
# The reference capture above requires literal applications. For the Rust
# compiler and Mix, also verify the equivalent write through a local binding.
sed -i 's/^config :native_env,$/app = :native_env\nconfig app,/' "$runtime/config/runtime.exs" || exit
grep -qx 'config app,' "$runtime/config/runtime.exs" || exit
# A build with an entry runs config/runtime.exs too, so the functions its
# loader calls, such as Config's behind config_env/0, are converted beside
# what the entry reaches. A diagnostic from compiling ExNative's own standard
# library is an error rather than a warning shown as the user's.
run 0 exnative emit-rust "$runtime" --native --entry EnvEntrypoint.main/0 --diagnostics json --out-dir "$work/env-runtime-entry"
check_json 'all(.[]; .severity != "error")'
build_runtime_config env-runtime-entry
run 0 env -i PATH=/unavailable EXN_RUNTIME_PORT=4100 \
    "$work/env-runtime-entry/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$runtime_expected"
# Actor boot runs the same configuration before entry. The environment is
# shared with the child and the runtime config's process state stays local.
run 0 exnative emit-rust "$runtime" --actor --entry EnvEntrypoint.actor_entry/0 --diagnostics json --out-dir "$work/env-runtime-actor"
check_json 'all(.[]; .severity != "error")'
build_runtime_config env-runtime-actor CARGO_HOME="$work/cargo-actor"
run 0 env -i PATH=/unavailable EXN_RUNTIME_PORT=4100 EXN_WORKER_THREADS=2 \
    "$work/env-runtime-actor/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$runtime_expected"$'{"runtime", :empty}\n'
cp "$stdout" "$work/env-runtime-actor.native.out" || exit
pushd "$runtime" >/dev/null || exit
run 0 env -u EXN_RUNTIME_GREETING EXN_RUNTIME_PORT=4100 mix run --no-start --no-compile -e 'EnvEntrypoint.actor_entry()'
cmp -s "$stdout" "$work/env-runtime-actor.native.out" || die 'actor boot differs from Mix'
popd >/dev/null || exit

# An application name from the environment has no finite set of destinations.
# Reject the write instead of silently omitting it.
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$work/env-runtime-dynamic" || exit
cat > "$work/env-runtime-dynamic/config/runtime.exs" <<'EXS' || exit
import Config
app = String.to_atom(System.fetch_env!("EXN_RUNTIME_APP"))
config app, greeting: "runtime"
EXS
run 1 exnative check "$work/env-runtime-dynamic" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-UNSUPPORTED" and (.message | contains("runtime.exs")) and (.message | contains("not a literal atom or a finite choice of atoms")))'
# env_reject NAME CODE TEXT: the project $work/NAME, the app environment
# fixture with its entry point written just before, is rejected with CODE
# and a message containing TEXT.
env_reject() {
    local name=$1 code=$2 text=$3
    run 1 exnative check "$work/$name" --native --diagnostics json
    check_json "any(.[]; .code == \"$code\" and (.message | contains(\"$text\")))"
}
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$work/env-dynamic-key" || exit
cat > "$work/env-dynamic-key/lib/env_entrypoint.ex" <<'EX' || exit
defmodule EnvEntrypoint do
  def main, do: IO.inspect(Application.get_env(:native_env, key()))
  defp key, do: :greeting
end
EX
# The compiler can now prove a finite result from a local helper. Execute
# that case, then require a diagnostic when the key depends on external input.
run 0 exnative emit-rust "$work/env-dynamic-key" --native --diagnostics json --out-dir "$work/env-bounded"
check_json 'all(.[]; .severity != "error")'
build_generated env-bounded
run 0 env -i PATH=/unavailable "$work/env-bounded/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" $'"hello"\n'
sed -i 's/defp key, do: :greeting/defp key, do: String.to_atom(System.get_env("KEY", "greeting"))/' \
    "$work/env-dynamic-key/lib/env_entrypoint.ex" || exit
env_reject env-dynamic-key EXN-TYPE 'needs a literal key'
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$work/env-unknown-app" || exit
cat > "$work/env-unknown-app/lib/env_entrypoint.ex" <<'EX' || exit
defmodule EnvEntrypoint do
  def main, do: IO.inspect(Application.get_env(:not_in_project, :greeting))
end
EX
env_reject env-unknown-app EXN-CALL 'not part of this Mix project'

# Process.sleep/1 and :timer.sleep/1 compile from their definitions:
# receives without clauses, one in the `receive after:` keyword form with no
# do block. A native program's mailbox can never fill, so they only wait.
sleeper=$work/sleeper
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$sleeper" || exit
cat > "$sleeper/lib/env_entrypoint.ex" <<'EX' || exit
defmodule EnvEntrypoint do
  def main do
    Process.sleep(5)
    :timer.sleep(1)
    IO.puts("rested")
  end

  def bad_sleep, do: :timer.sleep(-1)
end
EX
run 0 exnative emit-rust "$sleeper" --native --diagnostics json --out-dir "$work/sleeper-native"
check_json 'all(.[]; .severity != "error")'
build_generated sleeper-native
run 0 env -i PATH=/unavailable "$work/sleeper-native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" $'rested\n'
run 0 exnative emit-rust "$sleeper" --native --entry EnvEntrypoint.bad_sleep/0 --diagnostics json --out-dir "$work/sleeper-bad"
check_json 'all(.[]; .severity != "error")'
build_generated sleeper-bad
run 1 env -i PATH=/unavailable "$work/sleeper-bad/target/x86_64-unknown-linux-musl/release/exnative-application"
grep -Fqx '** (ErlangError) Erlang error: :timeout_value' "$stderr" || { cat "$stderr" >&2; die 'native timeout_value report differs'; }
pushd "$sleeper" >/dev/null || exit
run 0 mix compile
run 0 mix run --no-start --no-compile -e 'EnvEntrypoint.main()'
expect_bytes "$stdout" $'rested\n'
run 1 mix run --no-start --no-compile -e 'EnvEntrypoint.bad_sleep()'
grep -Fqx '** (ErlangError) Erlang error: :timeout_value' "$stderr" || { cat "$stderr" >&2; die 'reference timeout_value report differs'; }
popd >/dev/null || exit

finish_part 'Application environment, runtime configuration and sleeping passed'
