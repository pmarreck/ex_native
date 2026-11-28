#!/usr/bin/env bash
set -uo pipefail
source "$1" || exit
fixtures=$2
out=$3
vendor=$4
frontend=$5
actor_vendor=$6
measure=$7
setup project
test_timeout=90s
project=$work/project
cp -r --no-preserve=mode,ownership "$fixtures/simple" "$project" || exit
mkdir -p "$work/cargo" || exit
cat > "$work/cargo/config.toml" <<TOML
[source.crates-io]
replace-with = "vendored"
[source.vendored]
directory = "$vendor"
TOML
test_env+=(CARGO_HOME="$work/cargo"
    "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes")

check_json() {
    jq -e -s "$1" "$stderr" >/dev/null || { cat "$stderr" >&2; die 'unexpected project diagnostic'; }
}

compile_and_compare() {
    local name=$1 oracle_env=$2 expected_value=$3
    run 0 exnative emit-rust "$project" --native --diagnostics json --out-dir "$work/$name"
    check_json 'all(.[]; .severity != "error")'
    run 0 cargo build --manifest-path "$work/$name/Cargo.toml" \
        --frozen --release --target x86_64-unknown-linux-musl
    run 0 env -i PATH=/unavailable "$work/$name/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stdout" "$expected_value"
    cp "$stdout" "$work/$name.native.out" || exit
    pushd "$project" >/dev/null || exit
    run 0 env "MIX_ENV=$oracle_env" mix run --no-start --no-compile -e 'ProjectEntrypoint.main()'
    cmp -s "$stdout" "$work/$name.native.out" || die 'native project output differs from BEAM'
    popd >/dev/null || exit
}

compile_and_compare dev dev $'41\n'
test_env+=(MIX_ENV=test)
compile_and_compare test test $'49\n'
test_env+=(MIX_ENV=dev)

# A cached project must invalidate changed path-dependency bytecode.
sed 's/value \* 2/value * 3/' "$project/packages/util/lib/util.ex" > "$work/updated-util.ex" || exit
cp "$work/updated-util.ex" "$project/packages/util/lib/util.ex" || exit
compile_and_compare updated dev $'61\n'

# Honor Mix source-path configuration rather than assuming lib/.
mv "$project/lib" "$project/source" || exit
sed 's/app: :native_project,/app: :native_project, elixirc_paths: ["source"],/' \
    "$project/mix.exs" > "$work/configured-project.exs" || exit
cp "$work/configured-project.exs" "$project/mix.exs" || exit
compile_and_compare configured dev $'61\n'

# A dependency's main/0 must not become the application entry.
sed 's/def main/def start/' "$project/source/a_entry.ex" > "$work/entry.ex" || exit
cp "$work/entry.ex" "$project/source/a_entry.ex" || exit
run 1 exnative check "$project" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-ENTRY" and (.message | contains("no public main/0")))'
run 0 exnative check "$project" --native --entry ProjectEntrypoint.start/0 --diagnostics json
check_json 'all(.[]; .severity != "error")'
# Project loading keeps only reachable dependency code, so an explicit entry
# in a dependency must reach the frontend.
run 0 exnative check "$project" --native --entry ProjectDependency.main/0 --diagnostics json
check_json 'all(.[]; .severity != "error")'

cp -r --no-preserve=mode,ownership "$fixtures/simple" "$work/broken" || exit
printf 'defmodule BrokenProject do\n  def main(\n' > "$work/broken/lib/a_entry.ex" || exit
run 1 exnative check "$work/broken" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-SOURCE" and .severity == "error" and (.span.file | endswith("/broken/lib/a_entry.ex")) and .span.line >= 1 and (.message | contains("terminator")))'

cp -r --no-preserve=mode,ownership "$fixtures/simple" "$work/missing" || exit
sed 's@packages/helper@missing-helper@' "$fixtures/simple/mix.exs" > "$work/missing/mix.exs" || exit
run 1 exnative check "$work/missing" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-SOURCE" and (.message | contains("dependencies")))'

cp -r --no-preserve=mode,ownership "$fixtures/simple" "$work/unsupported" || exit
cat > "$work/unsupported/lib/a_entry.ex" <<'ELIXIR'
defmodule ProjectEntrypoint do
  def main, do: ProjectDependency.unsupported()
end
ELIXIR
run 1 exnative check "$work/unsupported" --native
grep -Eq '^[[:space:]]*[0-9]+ \|.*System.cmd' "$stderr" ||
    { cat "$stderr" >&2; die 'dependency error lost its source excerpt'; }
grep -Fq '/packages/helper/lib/helper.ex:' "$stderr" || die 'dependency error lost its source file'

# Application environment: configuration over .app defaults, stores that
# widen a key's layout, absent keys, and preloaded applications.
appenv=$work/appenv
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$appenv" || exit
env_expected=$'"hello"\nnil\n7\n{:ok, [max: 10, min: 1]}\n:error\n{:fast, 3}\n"changed"\nnil\n1\n:auto\n5\n{:error, {:already_loaded, :native_env}}\n{:error, {:already_loaded, :env_helper}}\n'
env_missing='** (ArgumentError) could not fetch application environment :never_set for application :native_env because configuration at :never_set was not set'
env_build() {
    local name=$1 cargo_home=$2
    shift 2
    run 0 exnative emit-rust "$appenv" "$@" --diagnostics json --out-dir "$work/$name"
    check_json 'all(.[]; .severity != "error")'
    run 0 env CARGO_HOME="$cargo_home" cargo build --manifest-path "$work/$name/Cargo.toml" \
        --frozen --release --target x86_64-unknown-linux-musl
}
env_build env-native "$work/cargo" --native
run 0 env -i PATH=/unavailable "$work/env-native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$env_expected"
mkdir -p "$work/cargo-actor" || exit
cat > "$work/cargo-actor/config.toml" <<TOML
[source.crates-io]
replace-with = "vendored"
[source.vendored]
directory = "$actor_vendor"
TOML
env_build env-actor "$work/cargo-actor" --actor
run 0 env -i PATH=/unavailable "$work/env-actor/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$env_expected"
env_build env-missing "$work/cargo" --native --entry EnvEntrypoint.missing/0
run 1 env -i PATH=/unavailable "$work/env-missing/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" $'before\n'
grep -Fqx -- "$env_missing" "$stderr" || { cat "$stderr" >&2; die 'native fetch_env! error differs'; }
pushd "$appenv" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'EnvEntrypoint.main()'
expect_bytes "$stdout" "$env_expected"
run 1 mix run --no-start --no-compile -e 'EnvEntrypoint.missing()'
expect_bytes "$stdout" $'before\n'
grep -Fqx -- "$env_missing" "$stderr" || { cat "$stderr" >&2; die 'reference fetch_env! error differs'; }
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
  end
end
EX
runtime_expected=$'"runtime"\n[min: 1, max: 20]\n:runtime_dev\n:host\n[http: [port: 4100]]\n{:fast, 3}\n'
run 0 exnative emit-rust "$runtime" --native --diagnostics json --out-dir "$work/env-runtime-native"
check_json 'all(.[]; .severity != "error")'
run 0 env CARGO_HOME="$work/cargo" cargo build --manifest-path "$work/env-runtime-native/Cargo.toml" \
    --frozen --release --target x86_64-unknown-linux-musl
run 0 env -i PATH=/unavailable EXN_RUNTIME_PORT=4100 \
    "$work/env-runtime-native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$runtime_expected"
pushd "$runtime" >/dev/null || exit
run 0 env -u EXN_RUNTIME_GREETING EXN_RUNTIME_PORT=4100 mix run --no-start --no-compile -e 'EnvEntrypoint.main()'
expect_bytes "$stdout" "$runtime_expected"
popd >/dev/null || exit
# A build with an entry runs config/runtime.exs too, so the functions its
# loader calls, such as Config's behind config_env/0, are converted beside
# what the entry reaches. A diagnostic from compiling ExNative's own standard
# library is an error rather than a warning shown as the user's.
run 0 exnative emit-rust "$runtime" --native --entry EnvEntrypoint.main/0 --diagnostics json --out-dir "$work/env-runtime-entry"
check_json 'all(.[]; .severity != "error")'
run 0 env CARGO_HOME="$work/cargo" cargo build --manifest-path "$work/env-runtime-entry/Cargo.toml" \
    --frozen --release --target x86_64-unknown-linux-musl
run 0 env -i PATH=/unavailable EXN_RUNTIME_PORT=4100 \
    "$work/env-runtime-entry/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$runtime_expected"
# Actor processes have no dictionary for Config yet.
run 1 exnative check "$runtime" --actor --diagnostics json
check_json 'any(.[]; .code == "EXN-UNSUPPORTED" and (.message | contains("per-process dictionary")))'

# Values config/runtime.exs would set must never be silently skipped: a
# config call whose application or key is not literal cannot be hydrated.
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$work/env-runtime-dynamic" || exit
printf 'import Config\napp = :native_env\nconfig app, greeting: "runtime"\n' > "$work/env-runtime-dynamic/config/runtime.exs" || exit
run 1 exnative check "$work/env-runtime-dynamic" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-UNSUPPORTED" and (.message | contains("runtime.exs")) and (.message | contains("not a literal atom")))'
env_reject() {
    local name=$1 body=$2 code=$3 text=$4
    cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$work/$name" || exit
    printf 'defmodule EnvEntrypoint do\n%s\nend\n' "$body" > "$work/$name/lib/env_entrypoint.ex" || exit
    run 1 exnative check "$work/$name" --native --diagnostics json
    check_json "any(.[]; .code == \"$code\" and (.message | contains(\"$text\")))"
}
env_reject env-dynamic-key $'  def main, do: IO.inspect(Application.get_env(:native_env, key()))\n  defp key, do: :greeting' \
    EXN-TYPE 'needs a literal key'
env_reject env-unknown-app '  def main, do: IO.inspect(Application.get_env(:not_in_project, :greeting))' \
    EXN-CALL 'not part of this Mix project'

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
run 0 env CARGO_HOME="$work/cargo" cargo build --manifest-path "$work/sleeper-native/Cargo.toml" \
    --frozen --release --target x86_64-unknown-linux-musl
run 0 env -i PATH=/unavailable "$work/sleeper-native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" $'rested\n'
run 0 exnative emit-rust "$sleeper" --native --entry EnvEntrypoint.bad_sleep/0 --diagnostics json --out-dir "$work/sleeper-bad"
check_json 'all(.[]; .severity != "error")'
run 0 env CARGO_HOME="$work/cargo" cargo build --manifest-path "$work/sleeper-bad/Cargo.toml" \
    --frozen --release --target x86_64-unknown-linux-musl
run 1 env -i PATH=/unavailable "$work/sleeper-bad/target/x86_64-unknown-linux-musl/release/exnative-application"
grep -Fqx '** (ErlangError) Erlang error: :timeout_value' "$stderr" || { cat "$stderr" >&2; die 'native timeout_value report differs'; }
pushd "$sleeper" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'EnvEntrypoint.main()'
expect_bytes "$stdout" $'rested\n'
run 1 mix run --no-start --no-compile -e 'EnvEntrypoint.bad_sleep()'
grep -Fqx '** (ErlangError) Erlang error: :timeout_value' "$stderr" || { cat "$stderr" >&2; die 'reference timeout_value report differs'; }
popd >/dev/null || exit

# Erlang dependencies are translated and compiled natively. Failures must
# report what Elixir reports, up to the stacktrace.
erlangdep=$work/erlangdep
cp -r --no-preserve=mode,ownership "$fixtures/erlangdep" "$erlangdep" || exit
erl_expected=$':positive\n:negative\n10\n{2, 3}\n:none\n{:ok, 3}\n{:error, :divide_by_zero}\n[4, 16]\n{"abc", "de"}\n{:thrown, :thrown}\n{:ok, 42}\n{:bad_input, :other}\n:positive\n:done\n{"ada", 2}\n'
erl_build() {
    local name=$1
    shift
    run 0 exnative emit-rust "$erlangdep" --native "$@" --diagnostics json --out-dir "$work/$name"
    check_json 'all(.[]; .severity != "error")'
    run 0 cargo build --manifest-path "$work/$name/Cargo.toml" \
        --frozen --release --target x86_64-unknown-linux-musl
}
# The report up to the first stacktrace line; BEAM frames start with the
# application and version, and built-in function frames have no source
# location, while native frames start with the source file. BEAM pads the
# blank lines of a function clause report, which the native report, like
# the other checks, does not reproduce.
error_report() {
    sed -E -e '/^    (\([a-z_][a-z0-9_]* [0-9][^)]*\) |[^ (]+:[0-9]+: )/,$d' -e 's/[[:space:]]+$//' "$stderr"
}
# Compiling runs the code of the macros it expands: the first build names
# their modules in a note, and a build with nothing to compile has none.
run 0 exnative check "$erlangdep" --native --entry UsesMacros.run/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-MACROS" and .message == "compiling ran macro code from 1 module(s): MyMacros")'
run 0 exnative check "$erlangdep" --native --entry UsesMacros.run/0 --diagnostics json
check_json 'all(.[]; .code != "EXN-MACROS")'
erl_build erl-native
run 0 env -i PATH=/unavailable "$work/erl-native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$erl_expected"
cp "$stdout" "$work/erlang-dependency.native.out" || exit
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'ErlangEntrypoint.main()'
expect_bytes "$stdout" "$erl_expected"
popd >/dev/null || exit
lib_expected=$'[9, 0, 7, 1]\n123\n[1, 2, 3, 4, 5]\n6\n[a: 3, b: 2]\n{:b, 2}\ntrue\n[3, 2, 1]\n[a: 1, b: 3, c: 4]\n[a: 1, b: 5, c: 4]\n'
erl_build erl-library --entry ErlangEntrypoint.library/0
run 0 env -i PATH=/unavailable "$work/erl-library/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$lib_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'ErlangEntrypoint.library()'
expect_bytes "$stdout" "$lib_expected"
popd >/dev/null || exit
env_expected=$'"h\xc3\xa9llo"\nnil\n"fallback"\n{:ok, "h\xc3\xa9llo"}\n[97, 255, 98]\n'
erl_build erl-env --entry ErlangEntrypoint.env/0
run 0 env -i PATH=/unavailable EXN_TEST_TEXT=$'h\xc3\xa9llo' EXN_TEST_BYTES=$'a\xffb' \
    "$work/erl-env/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$env_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 env -u EXN_TEST_MISSING EXN_TEST_TEXT=$'h\xc3\xa9llo' EXN_TEST_BYTES=$'a\xffb' \
    mix run --no-start --no-compile -e 'ErlangEntrypoint.env()'
expect_bytes "$stdout" "$env_expected"
popd >/dev/null || exit
dispatch_expected=$'42\n20\n"HI!"\n8\n'
erl_build erl-dispatch --entry Dispatch.demo/0
run 0 env -i PATH=/unavailable "$work/erl-dispatch/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$dispatch_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'Dispatch.demo()'
expect_bytes "$stdout" "$dispatch_expected"
popd >/dev/null || exit
# A receiver computed at run time still needs a direct module call.
run 1 exnative check "$erlangdep" --native --entry Dispatch.computed/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-TYPE-UNRESOLVED" and (.message | contains("statically resolved module")))'
dict_expected=$'nil\nnil\n1\n2\n"unset"\n"ada"\n2\nnil\n:gone\n{:undefined, 5, :undefined}\n{5, 7, :undefined}\n"two"\n'
erl_build erl-dictionary --entry ErlangEntrypoint.dictionary/0
run 0 env -i PATH=/unavailable "$work/erl-dictionary/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$dict_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'ErlangEntrypoint.dictionary()'
expect_bytes "$stdout" "$dict_expected"
popd >/dev/null || exit
for entry in mismatch no_branch no_clause bad_key bad_env; do
    erl_build "erl-$entry" --entry "ErlangEntrypoint.$entry/0"
    run 1 env -i PATH=/unavailable "$work/erl-$entry/target/x86_64-unknown-linux-musl/release/exnative-application"
    error_report > "$work/erl-$entry.native.err" || exit
    pushd "$erlangdep" >/dev/null || exit
    run 1 mix run --no-start --no-compile -e "ErlangEntrypoint.$entry()"
    popd >/dev/null || exit
    error_report > "$work/erl-$entry.beam.err" || exit
    [[ -s "$work/erl-$entry.beam.err" ]] || die "reference $entry error report is empty"
    cmp -s "$work/erl-$entry.native.err" "$work/erl-$entry.beam.err" ||
        { diff "$work/erl-$entry.beam.err" "$work/erl-$entry.native.err" >&2; die "native $entry error report differs from BEAM"; }
done

# Structs built from literal fields, and exceptions raised with erlang:error/1
# reported as Elixir's top-level report shows them, KeyError hints included.
built_expected=$'%Point{x: 1, y: 0}\n%Point{x: 3, y: 2}\n%Overdrawn{amount: 5, message: "overdrawn"}\n'
erl_build erl-built --entry Raising.built/0
run 0 env -i PATH=/unavailable "$work/erl-built/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$built_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'Raising.built()'
expect_bytes "$stdout" "$built_expected"
popd >/dev/null || exit
for entry in missing_key near_keyword near_map overdrawn overdrawn_message keyword_match; do
    erl_build "raise-$entry" --entry "Raising.$entry/0"
    run 1 env -i PATH=/unavailable "$work/raise-$entry/target/x86_64-unknown-linux-musl/release/exnative-application"
    error_report > "$work/raise-$entry.native.err" || exit
    pushd "$erlangdep" >/dev/null || exit
    run 1 mix run --no-start --no-compile -e "Raising.$entry()"
    popd >/dev/null || exit
    error_report > "$work/raise-$entry.beam.err" || exit
    [[ -s "$work/raise-$entry.beam.err" ]] || die "reference $entry error report is empty"
    cmp -s "$work/raise-$entry.native.err" "$work/raise-$entry.beam.err" ||
        { diff "$work/raise-$entry.beam.err" "$work/raise-$entry.native.err" >&2; die "native $entry error report differs from BEAM"; }
done
grep -Fqx 'Did you mean:' "$work/raise-near_keyword.native.err" || die 'the keyword KeyError report lacks its hint'
grep -Fqx '    * :maple' "$work/raise-near_map.native.err" || die 'the map KeyError report lacks its hint'
rescues_expected=$'{:b, [a: 1]}\n7\n%Overdrawn{amount: nil, message: "custom"}\n:caught\noverdrawn\n'
erl_build erl-rescues --entry Raising.rescues/0
run 0 env -i PATH=/unavailable "$work/erl-rescues/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$rescues_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'Raising.rescues()'
expect_bytes "$stdout" "$rescues_expected"
popd >/dev/null || exit
# A map that may be an exception, a catch :error clause that may catch an
# exception struct, and a rescue binding of a class the body also raises
# natively are rejected rather than handled differently from BEAM.
run 1 exnative check "$erlangdep" --native --entry Raising.map_reason/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-UNSUPPORTED" and (.message | contains("may be an exception struct")))'
run 1 exnative check "$erlangdep" --native --entry Raising.caught_error/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-UNSUPPORTED" and (.message | contains("catch :error clauses that may catch KeyError")))'
run 1 exnative check "$erlangdep" --native --entry Raising.mixed_rescue/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-UNSUPPORTED" and (.message | contains("both as a struct and natively")))'

# Code after an expression that always raises is not typed.
unreachable_expected=$'[mode: :serial, type: :temporary]\n[mode: :serial, type: :permanent]\n'
erl_build erl-unreachable --entry Unreachable.run/0
run 0 env -i PATH=/unavailable "$work/erl-unreachable/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$unreachable_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'Unreachable.run()'
expect_bytes "$stdout" "$unreachable_expected"
popd >/dev/null || exit

# Actor builds raise exception structs, deliver them to monitors as typed
# exit reasons, and rescue them. BEAM's Logger crash reports are silenced;
# native builds print the crash banners to stderr.
actor_exceptions_expected=$'{:key_error, :b, [a: 1]}\n{:overdrawn, 7}\n{3, "overdrawn"}\n'
run 0 exnative emit-rust "$erlangdep" --actor --entry ActorExceptions.run/0 --diagnostics json --out-dir "$work/erl-actor-exceptions"
check_json 'all(.[]; .severity != "error")'
run 0 env CARGO_HOME="$work/cargo-actor" cargo build --manifest-path "$work/erl-actor-exceptions/Cargo.toml" \
    --frozen --release --target x86_64-unknown-linux-musl
run 0 env -i PATH=/unavailable "$work/erl-actor-exceptions/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$actor_exceptions_expected"
grep -Fqx '** (ActorOverdrawn) overdrawn' "$stderr" || { cat "$stderr" >&2; die 'actor exception report missing'; }
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'Logger.configure(level: :none); ActorExceptions.run()'
expect_bytes "$stdout" "$actor_exceptions_expected"
popd >/dev/null || exit

# Erlang dependency code: erlang:error/2 with badarg, node/0, and a clause
# that the argument types make unreachable, which must not compile; when
# the guard is not proven, the unsupported clause is compiled and rejected.
erlang_errors_expected=$'42\n{:items, 2}\n:nonode@nohost\nargument error\n'
erl_build erl-errors --entry ErlangErrors.run/0
run 0 env -i PATH=/unavailable "$work/erl-errors/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$erlang_errors_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'ErlangErrors.run()'
expect_bytes "$stdout" "$erlang_errors_expected"
popd >/dev/null || exit
run 1 exnative check "$erlangdep" --native --entry ErlangErrors.unproven/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-TARGET" and .message == "erlang.self/0 requires the actor target; build with --actor")'

# A native build names the outermost call into a process service and the
# target that supports it.
run 1 exnative check "$erlangdep" --native --entry NeedsActors.start_applications/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-TARGET" and .message == "Application.ensure_all_started/1 requires the actor target; build with --actor" and .path[-1] == "actors")'
run 1 exnative check "$erlangdep" --native --entry NeedsActors.start_server/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-TARGET" and .message == "Agent.start_link/1 requires the actor target; build with --actor")'

# The frontend's dependency reachability walk.
run 0 elixir -r "$frontend/reach.exs" "$fixtures/reach-test.exs"
grep -Fqx 'Result: 6 passed' "$stdout" || { cat "$stdout" "$stderr" >&2; die 'reachability tests failed'; }

# What these programs take from original Elixir or Erlang code, the measure
# for decision 0010 (docs/plan_context/original-code-measure.md).
# It reads the reachability report of every program emitted above, so a new
# fixture is measured without being listed here.
reports=("$work"/*/reachability.json)
projects=("$work"/*/Cargo.toml)
(( ${#reports[@]} >= 20 && ${#reports[@]} == ${#projects[@]} )) ||
    die "expected a reachability report for each of at least 20 emitted programs, found ${#reports[@]} for ${#projects[@]}"
run 0 bash "$measure" "$work/original-code" "${reports[@]%/reachability.json}"
cat "$stdout"

mkdir -p "$out" || exit
cp "$work/"*.native.out "$out/" || exit
cp -r "$work/original-code" "$out/" || exit
printf 'Mix project modules, transitive dependencies, macros, configuration, invalidation and diagnostics passed\n'
