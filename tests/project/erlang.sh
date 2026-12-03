#!/usr/bin/env bash
# The project-loading check, part erlang: Erlang dependencies translated and
# compiled natively, macros, dispatch, the process dictionary, and error
# reports.
# Usage: erlang.sh HELPERS FIXTURES OUT VENDOR FRONTEND ACTOR_VENDOR
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
cp -r --no-preserve=mode,ownership "$fixtures/erlangdep" "$erlangdep" || exit
erl_expected=$':positive\n:negative\n10\n{2, 3}\n:none\n{:ok, 3}\n{:error, :divide_by_zero}\n[4, 16]\n{"abc", "de"}\n{:thrown, :thrown}\n{:ok, 42}\n{:bad_input, :other}\n:positive\n:done\n{"ada", 2}\n'
# Compiling runs the code of the macros it expands: the first build names
# their modules in a note, and a build with nothing to compile has none.
run 0 exnative check "$erlangdep" --native --entry UsesMacros.run/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-MACROS" and .message == "compiling ran macro code from 1 module(s): MyMacros")'
run 0 exnative check "$erlangdep" --native --entry UsesMacros.run/0 --diagnostics json
check_json 'all(.[]; .code != "EXN-MACROS")'
# The inferred main reaches the Erlang dependency. GenServer is reachable
# only from other project functions, so capturing it detects an unpruned walk.
query_probe=$work/adapter-query
{
    printf '#!%s\n' "$BASH"
    cat <<'SHIM'
set -u
if [[ $1 != adapted || $2 != "$TMPDIR/exnative-adapted-$EXN_QUERY_OWNER-"* || ! -f $2 ]]; then
    printf 'adapter query path did not identify its owning VM\n' >&2
    exit 23
fi
printf '%s\n' "$2" >> "$EXN_QUERY_LOG" || exit
if [[ ${EXN_QUERY_REJECT:-0} == 1 ]]; then
    exit 17
fi
exec "$EXN_QUERY_COMPILER" "$@"
SHIM
} > "$query_probe" || exit
stat -c '%n mode %a owner %U' "$query_probe" > "$work/adapter-operations.log" || exit
chmod u+x "$query_probe" || exit
query_env=("EXN_ADAPTER_QUERY=$query_probe" "EXN_QUERY_COMPILER=$(command -v exnative)"
           "EXN_QUERY_LOG=$work/adapter-requests")

run 0 env "${query_env[@]}" \
    elixir -r "$frontend/capture.exs" -r "$frontend/project.exs" -e '
    [project] = System.argv()
    System.put_env("EXN_QUERY_OWNER", System.pid())
    {{:ok, %{modules: modules}}, _diagnostics} = ExNative.Frontend.Project.compile(project)
    true = Map.has_key?(modules, :erl_helper)
    false = Map.has_key?(modules, GenServer)
' -- "$erlangdep"
# Query files have an OS-process namespace and disappear even if the adapter fails.
run 0 env "${query_env[@]}" EXN_QUERY_REJECT=1 \
    elixir -r "$frontend/capture.exs" -r "$frontend/project.exs" -e '
    [project] = System.argv()
    System.put_env("EXN_QUERY_OWNER", System.pid())
    {{:error, %MatchError{term: {"", 17}}}, _diagnostics} =
      ExNative.Frontend.Project.compile(project, "Raising.built/0")
' -- "$erlangdep"
[[ -s $work/adapter-requests ]] || die 'project capture sent no adapter queries'
while IFS= read -r request; do
    [[ ! -e $request ]] || die "project capture retained an adapter query: $request"
done < "$work/adapter-requests"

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

finish_part 'Erlang dependencies, macros, dispatch and error reports passed'
