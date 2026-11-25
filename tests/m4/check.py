import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys
import tempfile


def restrict_native_process():
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    for limit, maximum in [
        (resource.RLIMIT_STACK, 256 * 1024),
        (resource.RLIMIT_AS, 32 * 1024 * 1024),
    ]:
        _, hard = resource.getrlimit(limit)
        resource.setrlimit(limit, (maximum, hard))


def run(*args, root, env, status=0, bounded_native=False):
    result = subprocess.run(args, cwd=root, env=env, capture_output=True, timeout=45,
                            preexec_fn=restrict_native_process if bounded_native else None)
    assert result.returncode == status, (args, result.returncode, result.stderr.decode(errors="replace"))
    return result


def check_profiles(paths, name, argument, stdout, root, env):
    for name, optimized in [(name, True), (f"{name}-debug", False)]:
        app = paths[name]
        native = run(app["executable"], argument, root=root, env=env, bounded_native=True)
        assert native.stdout == stdout, (name, argument, native.stdout)
        trace = Path(app["evidence"]) / "cargo-build.jsonl"
        artifacts = (json.loads(line) for line in trace.read_text().splitlines())
        artifact = next(entry for entry in artifacts if entry["reason"] == "compiler-artifact"
                        and entry["target"]["name"] == "exnative-application")
        assert artifact["profile"]["opt_level"] == ("s" if optimized else "0"), name
        assert artifact["profile"]["debug_assertions"] != optimized, name


def check_stack_control(control, root, env):
    shallow = run(control, "200", root=root, env=env, bounded_native=True)
    assert shallow.stdout == b"20100\n"
    large = run(control, "10000", root=root, env=env)
    assert large.stdout == b"50005000\n"
    exhausted = subprocess.run([control, "10000"], cwd=root, env=env, capture_output=True,
                               timeout=45, preexec_fn=restrict_native_process)
    assert exhausted.returncode in (-signal.SIGABRT, -signal.SIGSEGV), exhausted
    assert exhausted.stdout == b""
    if exhausted.returncode == -signal.SIGABRT:
        assert b"stack overflow" in exhausted.stderr, exhausted.stderr


def check(source, paths, root, env):
    for count in [0, 1, 101, 10_000_000]:
        argument = str(count)
        even, odd = ("true", "false") if count % 2 == 0 else ("false", "true")
        expected = f"{count}\n{even}\n{odd}\n{len(argument) + count % 2}\n".encode()
        oracle = run("elixir", "-r", source, "-e", "NativeTailCycles.main()", "--", argument, root=root, env=env)
        assert oracle.stdout == expected, (count, oracle.stdout)
        if paths:
            check_profiles(paths, "tail-cycles", argument, oracle.stdout, root, env)
    ordinary = run("elixir", "-r", source, "-e", "NativeTailCycles.nontail_entry()", root=root, env=env)
    assert ordinary.stdout == b"5\n2\n3\n0\n12\n"
    inferred = run("elixir", "-r", source, "-e", "NativeTailCycles.inferred_conditionals()", root=root, env=env)
    assert inferred.stdout == b"if\ncond\nwith\nbinary payload\natom_payload\n"
    indirect = run("elixir", "-r", source, "-e", "NativeTailCycles.indirect()", root=root, env=env)
    assert indirect.stdout == b"finished\n"
    if paths:
        native = run(paths["ordinary-recursion"]["executable"], root=root, env=env, bounded_native=True)
        assert native.stdout == ordinary.stdout
        recursion = Path(paths["ordinary-recursion"]["evidence"])
        report = json.loads((recursion / "reachability.json").read_text())
        assert {"non-tail-recursion", "tail-loop", "function-specialization"} <= report["capabilities"].keys()
        assert {"tail-dispatcher", "tail-become"}.isdisjoint(report["capabilities"])
        rust = (recursion / "main.rs").read_text()
        assert "continue 'exn_self" in rust and "exn_dispatch_" not in rust
        evidence = Path(paths["tail-cycles"]["evidence"])
        report = json.loads((evidence / "reachability.json").read_text())
        assert {"tail-loop", "tail-become", "tail-dispatcher", "tail-return-inferred"} <= report["capabilities"].keys()
        assert {"NativeTailParity.even/1", "NativeTailParityPeer.odd/1"} <= report["functions"].keys()
        assert report["dependencies"] == ["ibig"]
        generated = (evidence / "main.rs").read_text()
        assert generated.count("become exn_") == 2
        assert "continue 'exn_self" in generated
        assert generated.count("continue 'exn_dispatch") == 2
        native = run(paths["tail-inferred"]["executable"], root=root, env=env, bounded_native=True)
        assert native.stdout == inferred.stdout
        inferred_report = json.loads((Path(paths["tail-inferred"]["evidence"]) / "reachability.json").read_text())
        assert {"tail-loop", "tail-return-inferred", "function-specialization"} <= inferred_report["capabilities"].keys()
        native = run(paths["tail-capture"]["executable"], root=root, env=env, bounded_native=True)
        assert native.stdout == indirect.stdout
        captured = Path(paths["tail-capture"]["evidence"])
        capture_report = json.loads((captured / "reachability.json").read_text())
        assert {"function-capture", "tail-loop"} <= capture_report["capabilities"].keys()
        assert "continue 'exn_self" in (captured / "main.rs").read_text()

    for argv, expected in [("left payload", b"left payload\n"), ("right", b"right choice\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeTailCycles.indirect_choice()", "--", argv,
                     root=root, env=env)
        assert oracle.stdout == expected, (argv, oracle.stdout)
        if paths:
            check_profiles(paths, "tail-choice", argv, oracle.stdout, root, env)
    if paths:
        choice = Path(paths["tail-choice"]["evidence"])
        report = json.loads((choice / "reachability.json").read_text())
        assert {"closure-dispatch", "tail-dispatcher", "tail-return-inferred"} <= report["capabilities"].keys()

    for count, expected in [("0", b"0\n"), ("2000000", b"1\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeTailCycles.replace_state()", "--", count,
                     root=root, env=env)
        assert oracle.stdout == expected
        if paths:
            check_profiles(paths, "tail-replace", count, oracle.stdout, root, env)
    if paths:
        replacement = Path(paths["tail-replace"]["evidence"])
        report = json.loads((replacement / "reachability.json").read_text())
        assert {"tail-loop", "bit-construction"} <= report["capabilities"].keys()

    for count, expected in [("10000000", b"atom state\n"), ("10000001", b"tuple state\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeTailCycles.changing_layout()", "--", count,
                     root=root, env=env)
        assert oracle.stdout == expected
        if paths:
            check_profiles(paths, "tail-layouts", count, oracle.stdout, root, env)
    if paths:
        layouts = Path(paths["tail-layouts"]["evidence"])
        report = json.loads((layouts / "reachability.json").read_text())
        assert {"function-specialization", "tail-dispatcher", "tail-return-inferred"} <= report["capabilities"].keys()


    for count, expected in [("0", b"stop\n0\n"), ("1", b"0\n1\n"), ("2", b"1\n2\n"), ("1000000", b"2\n2\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeTailResults.main()", "--", count,
                     root=root, env=env)
        assert oracle.stdout == expected and oracle.stderr == b"", oracle
        if paths:
            check_profiles(paths, "tail-results", count, oracle.stdout, root, env)
    if paths:
        results = Path(paths["tail-results"]["evidence"])
        report = json.loads((results / "reachability.json").read_text())
        assert {"tail-dispatcher", "tail-dispatcher-result-union", "non-tail-recursion"} <= report["capabilities"].keys()


if __name__ == "__main__":
    fixtures = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix="exnative-tail-") as scratch:
        root = Path(scratch)
        env = {"PATH": os.environ["PATH"], "HOME": str(root), "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2"}
        if paths:
            check_stack_control(Path(sys.argv[3]).resolve(), root, env)
        check(fixtures / "cycles.ex", paths, root, env)
    print("Debug and release tail transfers passed with bounded native stack and address space")
