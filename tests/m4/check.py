import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile


def restrict_native_process():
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


def check(source, paths, root, env):
    for count in [0, 1, 101, 10_000_000]:
        argument = str(count)
        even, odd = ("true", "false") if count % 2 == 0 else ("false", "true")
        expected = f"{count}\n{even}\n{odd}\n{len(argument) + count % 2}\n".encode()
        oracle = run("elixir", "-r", source, "-e", "NativeTailCycles.main()", "--", argument, root=root, env=env)
        assert oracle.stdout == expected, (count, oracle.stdout)
        if paths:
            native = run(paths["tail-cycles"]["executable"], argument, root=root, env=env, bounded_native=True)
            assert native.stdout == oracle.stdout, (count, native.stdout)
    oracle = run("elixir", "-r", source, "-e", "IO.puts(NativeTailCycles.nontail())", root=root, env=env)
    assert oracle.stdout == b"5\n"
    inferred = run("elixir", "-r", source, "-e", "NativeTailCycles.inferred_conditionals()", root=root, env=env)
    assert inferred.stdout == b"if\ncond\nwith\nbinary payload\natom_payload\n"
    indirect = run("elixir", "-r", source, "-e", "NativeTailCycles.indirect()", root=root, env=env)
    assert indirect.stdout == b"finished\n"
    if paths:
        rejected = run("exn", "check", source, "--native", "--entry", "NativeTailCycles.nontail/0",
                       "--diagnostics", "json", root=root, env=env, status=1)
        diagnostic = json.loads(rejected.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-RECURSION" and "requires a tail position" in diagnostic["message"]
        assert diagnostic["span"]["file"] == str(source)
        evidence = Path(paths["tail-cycles"]["evidence"])
        report = json.loads((evidence / "reachability.json").read_text())
        assert {"tail-loop", "tail-become", "tail-dispatcher", "tail-return-inferred"} <= report["capabilities"].keys()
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
            native = run(paths["tail-choice"]["executable"], argv, root=root, env=env, bounded_native=True)
            assert native.stdout == oracle.stdout
    if paths:
        choice = Path(paths["tail-choice"]["evidence"])
        report = json.loads((choice / "reachability.json").read_text())
        assert {"closure-dispatch", "tail-dispatcher", "tail-return-inferred"} <= report["capabilities"].keys()

    for count, expected in [("0", b"0\n"), ("2000000", b"1\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeTailCycles.replace_state()", "--", count,
                     root=root, env=env)
        assert oracle.stdout == expected
        if paths:
            native = run(paths["tail-replace"]["executable"], count, root=root, env=env, bounded_native=True)
            assert native.stdout == oracle.stdout
    if paths:
        replacement = Path(paths["tail-replace"]["evidence"])
        report = json.loads((replacement / "reachability.json").read_text())
        assert {"tail-loop", "bit-construction"} <= report["capabilities"].keys()

    for count, expected in [("10000000", b"atom state\n"), ("10000001", b"tuple state\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeTailCycles.changing_layout()", "--", count,
                     root=root, env=env)
        assert oracle.stdout == expected
        if paths:
            native = run(paths["tail-layouts"]["executable"], count, root=root, env=env, bounded_native=True)
            assert native.stdout == oracle.stdout
    if paths:
        layouts = Path(paths["tail-layouts"]["evidence"])
        report = json.loads((layouts / "reachability.json").read_text())
        assert {"function-specialization", "tail-dispatcher", "tail-return-inferred"} <= report["capabilities"].keys()
        rejected = run("exn", "check", source, "--native", "--entry", "NativeTailCycles.changing_nontail/0",
                       "--diagnostics", "json", root=root, env=env, status=1)
        diagnostic = json.loads(rejected.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-RECURSION" and "retained_layout/2" in diagnostic["message"]


if __name__ == "__main__":
    fixtures = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix="exnative-tail-") as scratch:
        root = Path(scratch)
        env = {"PATH": os.environ["PATH"], "HOME": str(root), "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2"}
        check(fixtures / "cycles.ex", paths, root, env)
    print("Tail loops, become transfers, and dispatchers passed with bounded native stack and address space")
