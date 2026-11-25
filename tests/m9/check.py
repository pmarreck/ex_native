import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def run(command, args, work, env):
    return subprocess.run(
        [*command, *args], cwd=work, env=env, capture_output=True, timeout=20,
    )


def banner(message):
    match = re.search(rb"(?m)^\*\* \(", message)
    if match is None:
        return b""
    message = message[match.start():].split(b"\n    ", 1)[0].strip()
    return re.sub(rb"#PID<[^>]+>", b"#PID", message)


def check_references(source, application, work, env):
    oracle = run(["elixir", "-r", source, "-e", "NativeActorReferences.main()"], (), work, env)
    native = run([application["executable"]], (), work, env)
    assert oracle.returncode == 0 and oracle.stdout == b"true\ntrue\ntrue\ntrue\ntrue\nmatched reference\n", oracle
    assert native.returncode == 0 and native.stdout == oracle.stdout, native
    graph = json.loads((Path(application["evidence"]) / "reachability.json").read_text())
    assert {"erlang.make_ref/0", "Process.alive?/1", "Kernel.is_reference/1"} <= graph["adapters"].keys(), graph


def check_registry(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "NativeActorRegistry.main()", "--"]
    native = [application["executable"]]
    beam = run(oracle, (), work, env)
    built = run(native, (), work, env)
    assert beam.returncode == 0 and beam.stdout == b"true\ntrue\ntrue\nfound by name\ntrue\ntrue\n", beam
    assert built.returncode == 0 and built.stdout == beam.stdout, built
    expected = {
        "missing": b"** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: invalid destination",
        "unregister": b"** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a pid",
        "reserved": b"** (FunctionClauseError) no function clause matching in Process.register/2",
        "duplicate": b"** (ArgumentError) could not register #PID with name :second because it is not alive, "
                     b"the name is already taken, or it has already been given another name",
    }
    for argument, message in expected.items():
        beam = run(oracle, (argument,), work, env)
        built = run(native, (argument,), work, env)
        assert beam.returncode == built.returncode == 1 and beam.stdout == built.stdout == b"", (beam, built)
        assert banner(beam.stderr) == banner(built.stderr) == message, (beam.stderr, built.stderr)
    graph = json.loads((Path(application["evidence"]) / "reachability.json").read_text())
    assert {"Process.register/2", "Process.whereis/1", "Process.unregister/1"} <= graph["adapters"].keys(), graph


def check_monitors(source, application, work, env):
    oracle = run(["elixir", "-r", source, "-e", "NativeActorMonitors.main()"], (), work, env)
    native = run([application["executable"]], (), work, env)
    assert oracle.returncode == 0 and oracle.stderr == b"", oracle
    assert oracle.stdout == (
        b"normal\nfalse\nnoproc\nfinished\ntrue\nfalse\ntrue\nnormal\nfalse\n"
        b"retained second tuple\nretained unrelated message\nnormal\nrequested\n"
    ), oracle
    assert native.returncode == oracle.returncode and native.stderr == oracle.stderr, native
    assert native.stdout == oracle.stdout, (native, oracle)
    graph = json.loads((Path(application["evidence"]) / "reachability.json").read_text())
    assert {"erlang.monitor/2", "Process.demonitor/1", "erlang.demonitor/2"} <= graph["adapters"].keys(), graph
    assert {"erlang.spawn_monitor/1", "erlang.spawn_monitor/3"} <= graph["adapters"].keys(), graph


def check_signals(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "NativeActorSignals.main()", "--"]
    native = [application["executable"]]
    beam = run(oracle, (), work, env)
    built = run(native, (), work, env)
    assert beam.returncode == built.returncode == 0 and beam.stderr == built.stderr == b"", (beam, built)
    assert beam.stdout == (
        b"false\ntrue\ntrue\nno exit signal\ntrue\ntrue\nabnormal\nfalse\n"
        b"normal\nfalse\ntrue\ntrue\nkill\nno exit signal\ntrue\nnoproc\n"
        b"true\nkilled\ntrue\nshutdown\nno exit signal\ntrue\nnormal\n"
        b"failed\nfalse\nfalse\n"
    ), beam
    assert beam.stdout == built.stdout, (beam, built)
    expected = {
        "invalid_flag": b"** (ArgumentError) errors were found at the given arguments:\n\n"
                        b"  * 2nd argument: invalid value for this process flag",
        "missing_link": b"** (ErlangError) Erlang error: :noproc:\n\n"
                        b"  * 1st argument: the pid does not refer to an existing process",
    }
    for argument, message in expected.items():
        beam = run(oracle, (argument,), work, env)
        built = run(native, (argument,), work, env)
        assert beam.returncode == built.returncode == 1 and beam.stdout == built.stdout == b"", (beam, built)
        assert banner(beam.stderr) == banner(built.stderr) == message, (beam.stderr, built.stderr)
    graph = json.loads((Path(application["evidence"]) / "reachability.json").read_text())
    assert {
        "erlang.spawn_link/1", "erlang.spawn_link/3", "erlang.link/1",
        "erlang.unlink/1", "erlang.process_flag/2", "erlang.exit/2",
    } <= graph["adapters"].keys(), graph


def check_reasons(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "NativeActorReasons.main()"]
    beam = run(oracle, (), work, env)
    built = run([application["executable"]], (), work, env)
    assert beam.returncode == built.returncode == 0 and beam.stderr == built.stderr == b"", (beam, built)
    assert beam.stdout == built.stdout == b"caught throw\nreason payload\ntrue\n17\nlinked reason\n", (beam, built)

def check_races(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "NativeActorRaces.main()"]
    for command in (oracle, [application["executable"]]):
        result = run(command, (), work, env)
        assert result.returncode == 0 and result.stderr == b"", result
        assert result.stdout == b"registration, monitor, and unlink races passed\n", result


def check_arithmetic_failures(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeActorFailures.arithmetic()"]
    for operator, function in [("div", "divide"), ("rem", "remainder")]:
        for value in (17, -(2**80), 2**80):
            arguments = (operator, str(value))
            beam = run(oracle, arguments, work, env)
            built = run([application["executable"]], arguments, work, env)
            assert beam.returncode == built.returncode == 0 and beam.stderr == b"", (beam, built)
            assert beam.stdout.startswith(f"{operator}\n{function}\n".encode()), beam
            assert beam.stdout == built.stdout, (beam, built)


def check_isolation(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeActorIsolation.main()"]
    beam = run(oracle, (), work, env)
    built = run([application["executable"]], (), work, env)
    assert beam.returncode == built.returncode == 0 and beam.stderr == b"", (beam, built)
    assert built.stderr == b"** (RuntimeError) worker failed\n", built
    assert beam.stdout == built.stdout == (
        b"worker failed\nworker failed\ntrue\noriginal\nfirst,second\n"
        b"true\nsibling finished\n"
    ), (beam, built)


def check_anonymous_frames(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeActorFailures.distinct_frames()"]
    arguments = ("first", "second")
    beam = run(oracle, arguments, work, env)
    built = run([application["executable"]], arguments, work, env)
    assert beam.returncode == built.returncode == 0 and beam.stderr == b"", (beam, built)
    assert b"-launch_distinct/2-fun-0-" in beam.stdout and b"-launch_distinct/2-fun-1-" in beam.stdout, beam
    assert beam.stdout == built.stdout, (beam, built)


def check_same_line_frames(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeActorFailures.same_line_frames()"]
    beam = run(oracle, (), work, env)
    native = run([application["executable"]], (), work, env)
    assert beam.returncode == native.returncode == 0 and beam.stderr == b"", (beam, native)
    assert beam.stdout == native.stdout, (beam, native)
    first, first_name, first_file, first_line, last, last_name, last_file, last_line = beam.stdout.decode().splitlines()
    assert (first, last) == ("same-line first", "same-line second")
    assert (first_name, last_name) == ("-launch_same_line/0-fun-1-", "-launch_same_line/0-fun-0-")
    assert Path(first_file) == Path(last_file) == source and first_line == last_line
    assert "defp launch_same_line" in source.read_text().splitlines()[int(first_line) - 1]


def check_same_line_captures(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeActorFailures.captured_same_line_frames()", "--"]
    for args in [("α", "β"), ("same", "same")]:
        beam = run(oracle, args, work, env)
        native = run([application["executable"]], args, work, env)
        assert beam.returncode == native.returncode == 0 and beam.stderr == b"", (beam, native)
        assert beam.stdout == native.stdout, (beam, native)
        left, left_name, left_file, left_line, right, right_name, right_file, right_line = beam.stdout.decode().splitlines()
        assert (left, right) == args
        assert (left_name, right_name) == ("-launch_captured_same_line/2-fun-1-", "-launch_captured_same_line/2-fun-0-")
        assert Path(left_file) == Path(right_file) == source and left_line == right_line


def check_local_call_frames(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeLocalCallFrame.main()", "--"]
    for selection, closure in [("first", "-pair/0-fun-1-"), ("second", "-pair/0-fun-0-")]:
        beam = run(oracle, (selection,), work, env)
        native = run([application["executable"]], (selection,), work, env)
        expected = f"{selection}\n0\n{closure}\n0\n".encode()
        assert beam.returncode == native.returncode == 0 and beam.stderr == b"", (beam, native)
        assert native.stdout == beam.stdout == expected, (beam, native)
        assert banner(native.stderr) == b"** (RuntimeError) failed", native


def check_match_failures(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeActorFailures.matched()"]
    for argument, tag, function in [
        ("case", "case_clause", "case_failure"),
        ("assignment", "badmatch", "match_failure"),
        ("try", "try_clause", "try_failure"),
    ]:
        beam = run(oracle, (argument,), work, env)
        built = run([application["executable"]], (argument,), work, env)
        assert beam.returncode == built.returncode == 0 and beam.stderr == b"", (beam, built)
        expected_prefix = f"{tag}\n{function}\n".encode()
        assert beam.stdout.startswith(expected_prefix) and beam.stdout == built.stdout, (beam, built)


def check_with_failures(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeActorFailures.with_frames()"]
    for mode, name, arity, frame_count in [("tail", "with_tail", 1, 1), ("non-tail", "with_non_tail", 2, 2)]:
        beam = run(oracle, (mode,), work, env)
        built = run([application["executable"]], (mode,), work, env)
        assert beam.returncode == built.returncode == 0 and beam.stderr == b"", (beam, built)
        assert built.stderr == b'** (WithClauseError) no with clause matching:\n\n    {:payload, "with failure"}\n\n', built
        assert beam.stdout == built.stdout, (beam, built)
        lines = beam.stdout.decode().splitlines()
        assert lines[0] == "else_clause" and lines[1].startswith(f"-{name}/"), lines
        assert lines[2] == str(arity) and len(lines) == 1 + frame_count * 4, lines
        if frame_count == 2:
            assert lines[5] == name and lines[4] == lines[8], lines


def check_bad_boolean(source, paths, work, env):
    actor_oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeBadBoolean.main()", "--"]
    rescue_oracle = ["elixir", "-r", source, "-e", "NativeBadBoolean.rescue_bindings()", "--"]
    actor = [paths["bad-boolean"]["executable"]]
    rescue = [paths["rescue-bad-boolean"]["executable"]]
    for operator, boolean in (("and", "false"), ("or", "true")):
        for value in ("on", "off", "café"):
            args = (operator, value)
            invalid = value == "café"
            caught = f'{operator}\ntrue\n%BadBooleanError{{term: {{:payload, "café"}}, operator: :{operator}}}\n'
            result = caught if invalid else boolean + "\n"
            expected_rescue = result.encode()
            for command in (rescue_oracle, rescue):
                output = run(command, args, work, env)
                assert output.returncode == 0 and output.stdout == expected_rescue and output.stderr == b"", output
            beam = run(actor_oracle, args, work, env)
            native = run(actor, args, work, env)
            assert beam.returncode == native.returncode == 0 and beam.stderr == b"", (beam, native)
            assert beam.stdout == native.stdout, (beam, native)
            if invalid:
                expected_error = f'** (BadBooleanError) expected a boolean on left-side of "{operator}", got:\n\n    {{:payload, "café"}}\n\n'.encode()
                assert native.stderr == expected_error, native
                op, func, arity, filename, line = beam.stdout.decode().splitlines()
                assert (op, func, arity) == (operator, "perform", "2")
                assert Path(filename) == source
                assert f'perform("{operator}", value)' in source.read_text().splitlines()[int(line) - 1]
            else:
                assert native.stdout == b"normal\n" and native.stderr == b"", native


def check_failures(source, application, work, env):
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeActorFailures.main()"]
    beam = run(oracle, (), work, env)
    built = run([application["executable"]], (), work, env)
    assert beam.returncode == built.returncode == 0 and beam.stderr == b"", (beam, built)
    assert built.stderr == (
        b"** (RuntimeError) runtime message\n"
        b"** (ArgumentError) argument message\n"
        b"** (throw) {:data, [17, 32]}\n"
        b"** (RuntimeError) nested message\n"
        b"** (RuntimeError) deep message\n"
        b"** (RuntimeError) varied message\n"
        b"** (RuntimeError) anonymous message\n"
    ), built
    assert beam.stdout == built.stdout, (beam, built)
    lines = beam.stdout.splitlines()
    assert lines[0:2] == [b"runtime message", b"runtime_failure"], lines
    assert lines[4:6] == [b"argument message", b"argument_failure"], lines
    assert lines[8:10] == [b"uncaught throw", b"transfer"], lines
    assert lines[12:14] == [b"nested message", b"result_or_failure"], lines
    assert lines[16] == b"non_tail_to_error", lines
    definitions = source.read_text().splitlines()
    frames = [lines[i:i + 3] for i in (1, 5, 9, 13, 16)]
    for name, location, line in frames:
        assert Path(os.fsdecode(location)).name == source.name, location
        assert f"def {name.decode()}(" in definitions[int(line) - 1], line
    assert lines[19:25] == [b"2", b"8", b"sibling progressed", b"rescued in the parent", b"parent cleanup", b"caught"], lines
    message, function, location, line = lines[25:]
    assert message == b"anonymous message" and function == b"-spawn_anonymous/1-fun-0-", lines
    assert Path(os.fsdecode(location)).name == source.name, location
    assert "spawn_monitor(fn -> raise(message) end)" in definitions[int(line) - 1], line


def check_map_key(source, paths, work, env):
    definitions = source.read_text().splitlines()
    for mode, expression in [("binary", "word"), ("tuple", "{:entry, word}")]:
        line = next(index for index, definition in enumerate(definitions, 1)
                    if f"%{{map | {expression} => 2}}" in definition)
        for word in ("present", "café 🍊"):
            key = json.dumps(word, ensure_ascii=False)
            if mode == "tuple":
                key = f"{{:entry, {key}}}"
            message = f"key {key} not found"
            expected = {
                "monitor": f"{key}\n{line}\n",
                "rescue": f"%KeyError{{key: {key}, term: nil, message: nil}}\n{message}\n",
            }
            for kind in ("monitor", "rescue"):
                oracle = run(["elixir", "-r", source, "-e",
                              f"Logger.configure(level: :none); NativeMapKey.{kind}_key()", "--"],
                             (mode, word), work, env)
                native = run([paths[f"{kind}-map-key"]["executable"]], (mode, word), work, env)
                assert oracle.returncode == native.returncode == 0 and oracle.stderr == b"", (oracle, native)
                stdout = b"updated\n" if word == "present" else expected[kind].encode()
                assert native.stdout == oracle.stdout == stdout, (oracle, native)
                stderr = (f"** (KeyError) {message}".encode()
                          if kind == "monitor" and word != "present" else b"")
                assert banner(native.stderr) == stderr, native


def check_tuple_frames(source, application, work, env):
    line = next(index for index, text in enumerate(source.read_text().splitlines(), 1) if "defp triple(" in text)
    expected = "".join(f"-triple/1-fun-{slot}-\n{line}\n" for slot in (2, 1, 0)).encode()
    command = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeTupleFrames.main()", "--"]
    for word in ("same", "café"):
        beam = run(command, (word,), work, env)
        native = run([application["executable"]], (word,), work, env)
        assert beam.returncode == native.returncode == 0 and beam.stderr == b"", (beam, native)
        assert beam.stdout == native.stdout == expected, (beam, native)
        assert native.stderr == f"** (RuntimeError) {word}\n".encode() * 3, native


def check_bad_function(source, paths, work, env):
    command = ["elixir", "-r", source, "-e"]
    caught = [*command, "NativeBadFunction.caught()", "--"]
    monitored = [*command, "Logger.configure(level: :none); NativeBadFunction.monitored()", "--"]
    error_message = 'expected a function, got: {:invalid, "café"}'
    rescue_struct = '%BadFunctionError{term: {:invalid, "café"}}'
    for mode, output in {
        "valid": "27\ncleanup\n",
        "rescue": f"{rescue_struct}\n{error_message}\ncleanup\n",
        "catch": '{:invalid, "café"}\ncleanup\n',
    }.items():
        oracle = run(caught, (mode, "café"), work, env)
        native = run([paths["catch-bad-function"]["executable"]], (mode, "café"), work, env)
        assert oracle.returncode == native.returncode == 0 and oracle.stderr == native.stderr == b"", (oracle, native)
        assert oracle.stdout == native.stdout == output.encode(), (oracle, native)

    definitions = source.read_text().splitlines()
    origin = next(line for line, text in enumerate(definitions, 1) if "target.(27)" in text)
    caller = next(line for line, text in enumerate(definitions, 1) if "result = invoke(" in text)
    for mode, output in {"valid": b"27\nnormal\n", "invalid": f"{origin}\n{caller}\n".encode()}.items():
        oracle = run(monitored, (mode, "café"), work, env)
        native = run([paths["monitor-bad-function"]["executable"]], (mode, "café"), work, env)
        expected_error = f"** (BadFunctionError) {error_message}\n".encode() if mode == "invalid" else b""
        assert oracle.returncode == native.returncode == 0 and oracle.stderr == b"", (oracle, native)
        assert oracle.stdout == native.stdout == output, (oracle, native)
        assert native.stderr == expected_error, native


def check_map_key_argument(source, application, work, env):
    definitions = source.read_text().splitlines()
    oracle = ["elixir", "-r", source, "-e",
              "Logger.configure(level: :none); NativeMapKeyArgument.main()", "--"]
    native = [application["executable"]]
    cases = {"kernel": "kernel_key", "map": "map_key", "wrapped": "erlang_key"}
    caller = next(line for line, text in enumerate(definitions, 1) if "result = erlang_key(" in text)
    for api, function in cases.items():
        origin = next(line for line, text in enumerate(definitions, 1) if f"def {function}(" in text)
        for mode, word in [("map", "present"), ("map", "café"), ("invalid", "café")]:
            beam = run(oracle, (api, mode, word), work, env)
            compiled = run(native, (api, mode, word), work, env)
            assert beam.returncode == compiled.returncode == 0 and beam.stderr == b"", (beam, compiled)
            if mode == "invalid":
                expected_caller = caller if api == "wrapped" else "no caller"
                expected = f"{function}\n{origin}\n{expected_caller}\n".encode()
                error = '** (BadMapError) expected a map, got:\n\n    {:bad, "café"}\n\n'.encode()
            else:
                expected, error = b"normal\n", b""
            assert beam.stdout == compiled.stdout == expected, (beam, compiled)
            assert compiled.stderr == error, compiled


def check_cond_clause(source, paths, work, env):
    definitions = source.read_text().splitlines()
    origin = next(line for line, text in enumerate(definitions, 1) if '== "second"' in text)
    caller = next(line for line, text in enumerate(definitions, 1) if "result = evaluate(value)" in text)
    message = b"no cond clause evaluated to a truthy value"
    for value in ("first", "second", "missing"):
        oracle = run(["elixir", "-r", source, "-e", "NativeCondClause.rescue_cond()", "--"], (value,), work, env)
        native = run([paths["rescue-cond"]["executable"]], (value,), work, env)
        expected = b"%CondClauseError{}\n" + message + b"\n" if value == "missing" else (value + "\n").encode()
        assert oracle.returncode == native.returncode == 0 and oracle.stderr == native.stderr == b"", (oracle, native)
        assert oracle.stdout == native.stdout == expected, (oracle, native)
    for mode in ("direct", "wrapped"):
        for value in ("first", "missing"):
            oracle = run(["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeCondClause.monitor_cond()",
                          "--"], (mode, value), work, env)
            native = run([paths["monitor-cond"]["executable"]], (mode, value), work, env)
            if value == "missing":
                expected = f"evaluate\n{origin}\n".encode()
                if mode == "wrapped":
                    expected += f"wrapped\n{caller}\n".encode()
            else:
                expected = b"first\nnormal\n" if mode == "wrapped" else b"normal\n"
            assert oracle.returncode == native.returncode == 0 and oracle.stderr == b"", (oracle, native)
            assert oracle.stdout == native.stdout == expected, (oracle, native)
            assert banner(native.stderr) == (b"** (CondClauseError) " + message if value == "missing" else b""), native


def check_function_clause(source, paths, work, env):
    definitions = source.read_text().splitlines()
    origin = next(line for line, text in enumerate(definitions, 1) if 'def choose("known"' in text)
    caller = next(line for line, text in enumerate(definitions, 1) if "result = choose(value" in text)
    command = ["elixir", "-r", source, "-e",
               "Logger.configure(level: :none); NativeFunctionClause.monitor_clause()", "--"]
    for mode in ("direct", "wrapped"):
        for value, result in [("missing", None), ("known", b"found\n"), ("xy", b"two\n")]:
            oracle = run(command, (mode, value), work, env)
            native = run([paths["monitor-function-clause"]["executable"]], (mode, value), work, env)
            if result is None:
                expected = f"choose\n{origin}\n".encode()
                if mode == "wrapped":
                    expected += f"wrapped\n{caller}\n".encode()
                error = b"** (FunctionClauseError) no function clause matching in NativeFunctionClause.choose/2"
            else:
                expected = result + b"normal\n" if mode == "wrapped" else b"normal\n"
                error = b""
            assert oracle.returncode == native.returncode == 0 and oracle.stderr == b"", (oracle, native)
            assert oracle.stdout == native.stdout == expected, (oracle, native)
            assert banner(native.stderr) == error, native


if __name__ == "__main__":
    source = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text())
    with tempfile.TemporaryDirectory(prefix="exnative-local-processes-") as work:
        env = {
            "PATH": os.environ["PATH"], "HOME": work, "LANG": "C.UTF-8",
            "ERL_FLAGS": "+S 2:2", "TOKIO_WORKER_THREADS": "2",
        }
        check_references(source / "references.ex", paths["references"], work, env)
        check_registry(source / "registry.ex", paths["registry"], work, env)
        check_monitors(source / "monitors.ex", paths["monitors"], work, env)
        check_signals(source / "signals.ex", paths["signals"], work, env)
        check_reasons(source / "reasons.ex", paths["reasons"], work, env)
        check_failures(source / "failures.ex", paths["failures"], work, env)
        check_match_failures(source / "failures.ex", paths["match-failures"], work, env)
        check_with_failures(source / "failures.ex", paths["with-failures"], work, env)
        check_bad_boolean(source / "bad-boolean.ex", paths, work, env)
        check_map_key(source / "map-key.ex", paths, work, env)
        check_bad_function(source / "bad-function.ex", paths, work, env)
        check_map_key_argument(source / "map-key-argument.ex", paths["monitor-map-key-argument"], work, env)
        check_cond_clause(source / "cond-clause.ex", paths, work, env)
        check_function_clause(source / "function-clause.ex", paths, work, env)
        check_arithmetic_failures(source / "failures.ex", paths["arithmetic-failures"], work, env)
        check_anonymous_frames(source / "failures.ex", paths["anonymous-frames"], work, env)
        check_same_line_frames(source / "failures.ex", paths["same-line-frames"], work, env)
        check_same_line_captures(source / "failures.ex", paths["captured-same-line-frames"], work, env)
        check_tuple_frames(source / "tuple-frames.ex", paths["tuple-frames"], work, env)
        check_local_call_frames(source / "local-call-frames.ex", paths["local-call-frames"], work, env)
        check_races(source / "races.ex", paths["races"], work, env)
        check_isolation(source / "isolation.ex", paths["isolation"], work, env)
    print("Local actor references, name registration, monitors, and typed exit signals passed")
