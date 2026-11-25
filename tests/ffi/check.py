import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def run(command, work, env):
    return subprocess.run(command, cwd=work, env=env, capture_output=True, timeout=30)


def check(compiler, source, executable, evidence, oracle, work):
    env = {
        "PATH": os.environ["PATH"], "HOME": work, "LANG": "C.UTF-8",
        "ERL_FLAGS": "+S 2:2",
    }
    c = run([oracle], work, env)
    native = run([executable], work, env)
    expected = b"-2147483631\n-9223372036854775737\n4294967294\n18446744073709551614\n-2.5\n-5.75\n93\n33463\n5\n68\n-2.5\n18446744073709551608\n23\n2147483647\n-14\n-2147483647\n1.5\n18446744073709551615\n81\n0\n49\n0\n0\n0\n"
    assert c.returncode == native.returncode == 0 and c.stderr == native.stderr == b"", (c, native)
    assert c.stdout == native.stdout == expected, (c, native)
    for command in ("overflow", "array-overflow"):
        overflow = run([executable, command], work, env)
        assert overflow.returncode == 1 and overflow.stdout == b"", overflow
        assert overflow.stderr == b"** (ArgumentError) C argument 1 does not fit int32_t\n", overflow

    null = run([executable, "null"], work, env)
    assert null.returncode == 1 and null.stdout == b"", null
    assert null.stderr == b"** (RuntimeError) C acquisition function exnative_fixture_open returned null\n", null
    graph = json.loads((evidence / "reachability.json").read_text())
    emitted = (evidence / "main.rs").read_text()
    assert "ExNative.FFI.call/2" in graph["adapters"], graph
    assert "exnative_fixture_u64" in emitted and "exnative_unreachable_symbol" not in emitted
    assert emitted.count('#[link_name = "exnative_fixture_i32"]') == 1
    assert emitted.startswith("#![feature(explicit_tail_calls)]\n"), emitted[:240]
    assert emitted.count("#[repr(C)]\nstruct ExnCRecord_exn_window") == 1
    assert "f1: [i32; 3]," in emitted
    assert "fn exn_c_exnative_fixture_array(arg0: *const i32, arg1: i32)" in emitted
    assert "ExNative.FFI.with_handle/4" in graph["adapters"]
    assert '#[link_name = "exnative_fixture_close"]' in emitted
    assert "arg0: *const u8, len0: usize, arg1: u32, arg2: *const u8, len2: usize" in emitted

    for entry, expected in [
        ("conflict", "conflicting C declarations for exnative_fixture_i32"),
        ("conflicting_records", "conflicting C definitions for struct exn_pair"),
        ("flexible_array", "C struct arrays require a fixed length from 1 to 256"),
        ("wrong_record", "C argument 1 requires a matching tuple for struct exn_window"),
        ("wrong_array", "C argument 1 requires a matching tuple for const int32_t[4]"),
        ("mutable_array", "borrowed C arrays require a const scalar element type"),
        ("unspecified_array", "borrowed C arrays require a fixed length from 1 to 256"),
        ("pointer", "unsupported C return type"),
        ("missing_length", "a borrowed C byte pointer must be followed by size_t"),
        ("wrong_length", "a borrowed C byte pointer must be followed by size_t"),
        ("mutable_pointer", "unsupported C parameter type"),
        ("wrong_binary", "C argument 1 requires an Elixir Binary for const uint8_t *, size_t"),
        ("handle_result", "a C handle result requires ExNative.FFI.with_handle/4"),
        ("handle_escape", "a borrowed C handle cannot escape its callback"),
        ("handle_throw", "a borrowed C handle cannot leave its scope through a throw or exit"),
        ("handle_release", "a scoped C release function can only be invoked by ExNative.FFI.with_handle/4"),
        ("wrong_release", "a C release function must return void and take the acquired handle type"),
    ]:
        result = run([
            compiler, "check", source, "--native", "--entry", f"NativeCScalars.{entry}/0",
            "--diagnostics", "json",
        ], work, env)
        assert result.returncode == 1, result
        diagnostic = json.loads(result.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-FFI" and diagnostic["message"] == expected, diagnostic

    actor = run([
        compiler, "check", source, "--actor", "--entry", "NativeCScalars.main/0",
        "--diagnostics", "json",
    ], work, env)
    assert actor.returncode == 1, actor
    diagnostic = json.loads(actor.stderr.splitlines()[-1])
    assert diagnostic["code"] == "EXN-FFI", diagnostic
    assert diagnostic["message"] == "scoped C handles require the native target", diagnostic


def check_callbacks(compiler, source, executable, oracle, work):
    env = {
        "PATH": os.environ["PATH"], "HOME": work, "LANG": "C.UTF-8",
        "ERL_FLAGS": "+S 2:2",
    }
    reference = run([oracle, "callbacks"], work, env)
    native = run([executable], work, env)
    expected = b"callback factory\n-2\n-1\n0\n27\nvoid callback\n3.875\n"
    assert reference.returncode == native.returncode == 0, (reference, native)
    assert reference.stderr == native.stderr == b"", (reference, native)
    assert reference.stdout == native.stdout == expected, (reference, native)
    for argument, status, stdout, stderr in [
        ("raise", 0, b"0\n1\nraised by callback\n3\n", b""),
        ("throw", 0, b"0\n1\ncaught callback\n3\n", b""),
        ("exit", 0, b"0\n1\n7\n3\n", b""),
        ("thread", 1, b"", b"** (ArgumentError) C callback ran on a different thread\n"),
        ("reentry", 1, b"entered callback\n", b"** (ArgumentError) C callback reentered its own context\n"),
        ("overflow", 1, b"0\n", b"** (ArgumentError) C callback result does not fit int64_t\n"),
    ]:
        result = run([executable, argument], work, env)
        assert (result.returncode, result.stdout, result.stderr) == (status, stdout, stderr), result

    for target, entry, expected in [
        ("native", "bad_arity", "C callback must resolve to a function of arity 2"),
        ("native", "bad_result", "C callback must return an Elixir Integer for int64_t"),
        ("native", "missing_context", "a C callback parameter must be followed by void * context"),
        ("actor", "main", "scoped C callbacks require a native direct C call"),
    ]:
        result = run([
            compiler, "check", source, f"--{target}", "--entry", f"NativeCCallback.{entry}/0",
            "--diagnostics", "json",
        ], work, env)
        assert result.returncode == 1, result
        diagnostic = json.loads(result.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-FFI" and diagnostic["message"] == expected, diagnostic


if __name__ == "__main__":
    compiler, source, executable, evidence, oracle, callback_source, callbacks = (
        Path(argument).resolve() for argument in sys.argv[1:]
    )
    with tempfile.TemporaryDirectory(prefix="exnative-c-scalars-") as work:
        check(compiler, source, executable, evidence, oracle, work)
        check_callbacks(compiler, callback_source, callbacks, oracle, work)
    print("C scalars, arrays, structs, handles, and scoped callbacks passed the musl checks")
