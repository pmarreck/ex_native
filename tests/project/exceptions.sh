#!/usr/bin/env bash
# The project-loading check, part exceptions: structs, exceptions and their
# reports, rescues, unreachable code, actor exceptions, and target
# diagnostics.
# Usage: exceptions.sh HELPERS FIXTURES OUT VENDOR FRONTEND ACTOR_VENDOR PORT_REUSE
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
cp -r --no-preserve=mode,ownership "$fixtures/erlangdep" "$erlangdep" || exit

# Structs built from literal fields, and exceptions raised with erlang:error/1
# reported as Elixir's top-level report shows them, KeyError hints included.
built_expected=$'%Point{x: 1, y: 0}\n%Point{x: 3, y: 2}\n%Overdrawn{amount: 5, message: "overdrawn"}\n'
deadline_beam_dump=1 deadline_mix_lock_report="$fixtures/diagnostics/mix-lock-report.sh" erl_build erl-built --entry Raising.built/0
run 0 env -i PATH=/unavailable "$work/erl-built/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$built_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix compile
run 0 mix run --no-start --no-compile -e 'Raising.built()'
expect_bytes "$stdout" "$built_expected"
popd >/dev/null || exit

# The first ephemeral listener is Mix PubSub. Force the compiler to reuse
# its first build-lock port when it needs the same lock again.
mkdir "$work/reuse-build" || exit
cp -r --no-preserve=mode,ownership "$fixtures/erlangdep" "$work/reuse-build/erlangdep" || exit
deadline_beam_dump=1 deadline_mix_lock_report="$fixtures/diagnostics/mix-lock-report.sh" \
    run 0 env LD_PRELOAD="$7" EXN_REUSE_LOOPBACK_REFERENCE=2 \
    EXN_REUSE_LOOPBACK_RECEIPT="$work/reuse-bind.tsv" \
    "$EXN_MIX_CONTROL" emit-rust "$work/reuse-build/erlangdep" --native --entry Raising.built/0 \
    --diagnostics json --out-dir "$work/reuse-build/erl-built"
check_json 'all(.[]; .severity != "error")'
awk -F '\t' '
    $1 == "first" {pid = $2; port = $3}
    $1 == "reused" && $2 == pid && $3 == port && port > 0 {reused = 1}
    END {exit !reused}
' "$work/reuse-bind.tsv" || die 'the cold compiler did not reuse its build-lock port'
build_generated reuse-build/erl-built
run 0 env -i PATH=/unavailable "$work/reuse-build/erl-built/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$built_expected"
mkdir -p "$out" && cp "$work/reuse-bind.tsv" "$out/reuse-bind.tsv" || exit

for entry in missing_key near_keyword near_map overdrawn overdrawn_message overdrawn_struct odd_message keyword_match; do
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
rescues_expected=$'{:b, [a: 1]}\n7\n%Overdrawn{amount: nil, message: "custom"}\n:caught\noverdrawn\n{4, "overdrawn"}\n'
erl_build erl-rescues --entry Raising.rescues/0
run 0 env -i PATH=/unavailable "$work/erl-rescues/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$rescues_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'Raising.rescues()'
expect_bytes "$stdout" "$rescues_expected"
popd >/dev/null || exit
# A rescue binding of KeyError that the body raises both natively (a missing
# map field) and as a struct (Keyword.fetch!/2) takes either layout.
mixed_expected=$'{{:b, "key :b not found in:\\n\\n    %{a: 1}\\n"},\n {:c, "key :c not found in:\\n\\n    [a: 1]\\n"}}\n'
erl_build erl-mixed --entry Raising.mixed_rescue/0
run 0 env -i PATH=/unavailable "$work/erl-mixed/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$mixed_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'Raising.mixed_rescue()'
expect_bytes "$stdout" "$mixed_expected"
popd >/dev/null || exit

# A message/1 result that is not a binary is described as Exception.message/1
# describes it (the report of odd_message above shows the same text).
odd_expected=$'"got :not_a_string while retrieving Exception.message/1 for %OddMessage{kind: :atom} (expected a string)"\n"got 42 while retrieving Exception.message/1 for %OddMessage{kind: :number} (expected a string)"\n"a string"\n'
erl_build erl-odd --entry Raising.odd_messages/0
run 0 env -i PATH=/unavailable "$work/erl-odd/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$odd_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'Raising.odd_messages()'
expect_bytes "$stdout" "$odd_expected"
popd >/dev/null || exit

# catch :error catches a raised exception struct as the struct itself, and
# clauses choose between it and a native error's raw reason.
caught_expected=$'%KeyError{key: :b, term: [a: 1], message: nil}\n%Overdrawn{amount: 3, message: "overdrawn"}\n{:badkey, :b}\n{:struct, :c}\n'
erl_build erl-caught --entry Raising.caught_error/0
run 0 env -i PATH=/unavailable "$work/erl-caught/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" "$caught_expected"
pushd "$erlangdep" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'Raising.caught_error()'
expect_bytes "$stdout" "$caught_expected"
popd >/dev/null || exit

# A map that may be an exception is rejected rather than reported
# differently from BEAM.
run 1 exnative check "$erlangdep" --native --entry Raising.map_reason/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-UNSUPPORTED" and (.message | contains("may be an exception struct")))'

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
build_generated erl-actor-exceptions CARGO_HOME="$work/cargo-actor"
run_project_output actor "$work/erl-actor-exceptions/target/x86_64-unknown-linux-musl/release/exnative-application"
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
# process_info/2 is the outermost actor call, even though its pid comes
# from self/0. A direct request for the pid must still name self/0.
check_json 'any(.[]; .code == "EXN-TARGET" and .message == "erlang.process_info/2 requires the actor target; build with --actor" and .path == ["ErlangErrors.unproven/0", "erl_helper.tagged/2", "erlang.process_info/2", "actors"])'
cat > "$work/current_pid.ex" <<'EX' || exit
defmodule CurrentPid do
  def main, do: :erlang.self()
end
EX
run 1 exnative check "$work/current_pid.ex" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-TARGET" and .message == "erlang.self/0 requires the actor target; build with --actor")'

# A native build names the outermost call into a process service and the
# target that supports it.
run 1 exnative check "$erlangdep" --native --entry NeedsActors.start_applications/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-TARGET" and .message == "Application.ensure_all_started/1 requires the actor target; build with --actor" and .path[-1] == "actors")'
run 1 exnative check "$erlangdep" --native --entry NeedsActors.start_server/0 --diagnostics json
check_json 'any(.[]; .code == "EXN-TARGET" and .message == "Agent.start_link/1 requires the actor target; build with --actor")'
# Diagnosing Agent.start_link does not need to capture its implementation.
run 0 env "EXN_ADAPTER_QUERY=$(command -v exnative)" EXN_ADAPTER_TARGET=native \
    elixir "$fixtures/capture_boundary.exs" "$frontend" "$erlangdep" NeedsActors.start_server/0 \
    Elixir.NeedsActors Elixir.Agent,Elixir.GenServer,gen,gen_server,proc_lib

finish_part 'Structs, exceptions, rescues and target diagnostics passed'
