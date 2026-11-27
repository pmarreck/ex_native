#!/usr/bin/env bash
set -uo pipefail
source "$1" || exit
fixtures=$2
out=$3
vendor=$4
frontend=$5
actor_vendor=$6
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

# Values config/runtime.exs would set must never be silently skipped.
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$work/env-runtime" || exit
printf 'import Config\nconfig :native_env, greeting: "runtime"\n' > "$work/env-runtime/config/runtime.exs" || exit
run 1 exnative check "$work/env-runtime" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-UNSUPPORTED" and (.message | contains("runtime.exs")))'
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
erl_build erl-native
run 0 env -i PATH=/unavailable "$work/erl-native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$erl_expected"
cp "$stdout" "$work/erlang-dependency.native.out" || exit
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'ErlangEntrypoint.main()'
expect_bytes "$stdout" "$erl_expected"
popd >/dev/null || exit
lib_expected=$'[9, 0, 7, 1]\n123\n[1, 2, 3, 4, 5]\n6\n[a: 3, b: 2]\n{:b, 2}\ntrue\n[3, 2, 1]\n'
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

# The frontend's dependency reachability walk.
run 0 elixir -r "$frontend/reach.exs" "$fixtures/reach-test.exs"
grep -Fqx 'Result: 6 passed' "$stdout" || { cat "$stdout" "$stderr" >&2; die 'reachability tests failed'; }

mkdir -p "$out" || exit
cp "$work/"*.native.out "$out/" || exit
printf 'Mix project modules, transitive dependencies, macros, configuration, invalidation and diagnostics passed\n'
