import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile


def run(command, args, cwd, env, preexec_fn=None):
    return subprocess.run(
        [*command, *args], cwd=cwd, env=env, capture_output=True, timeout=30,
        preexec_fn=preexec_fn,
    )


def limits():
    stack = 256 * 1024
    memory = 64 * 1024**2
    resource.setrlimit(resource.RLIMIT_STACK, (stack, stack))
    resource.setrlimit(resource.RLIMIT_AS, (memory, memory))


def check(source, paths, work):
    env = {
        "PATH": os.environ["PATH"], "HOME": work, "LANG": "C.UTF-8",
        "ERL_FLAGS": "+S 2:2", "TOKIO_WORKER_THREADS": "1",
    }
    native = [paths["executable"]]
    oracle = ["elixir", "-r", source, "-e", "NativeActorWait.main()", "--"]
    completed_wait = b"timeout\nelapsed\ncleanup\n"
    bad_timeout = b"timeout\nbad timeout\ncleanup\n"
    for args, expected in [
        ((), b"timeout\nelapsed\n"),
        (("0",), completed_wait),
        (("2",), completed_wait),
        (("-1",), bad_timeout),
        (("4294967296",), bad_timeout),
        (("bad-atom",), bad_timeout),
        (("bad-binary",), bad_timeout),
        (("huge",), bad_timeout),
        (("raised",), b"rescued\n"),
        (("resource",), b"2\n0,1\n"),
        (("collector",), b"13\n"),
        (("self", "40"), b"repeated\n"),
        (("mutual", "40"), b"first\n"),
        (("mutual", "41"), b"second\n"),
        (("sum", "40"), b"820\n"),
    ]:
        beam = run(oracle, args, work, env)
        built = run(native, args, work, env)
        assert beam.returncode == 0 and beam.stdout == expected, (args, beam)
        assert built.returncode == 0 and built.stdout == beam.stdout, (args, built)

    args = ("native-error", "-1")
    beam = run(oracle, args, work, env)
    built = run(native, args, work, env)
    assert beam.returncode == built.returncode == 1, (beam, built)
    assert beam.stdout == built.stdout == b"timeout\n", (beam, built)
    assert beam.stderr.splitlines()[0] == built.stderr.splitlines()[0] == (
        b"** (ErlangError) Erlang error: :timeout_value"
    ), (beam, built)

    for mode, expected in [("self", b"repeated\n"), ("mutual", b"first\n")]:
        built = run(native, (mode, "10000000"), work, env, preexec_fn=limits)
        assert built.returncode == 0 and built.stdout == expected, (mode, built)

    evidence = Path(paths["evidence"])
    report = json.loads((evidence / "reachability.json").read_text())
    assert "actor-wait" in report["capabilities"], report
    generated = (evidence / "main.rs").read_text()
    assert "async fn exn_dispatch_" in generated and "continue 'exn_dispatch" in generated
    assert "continue 'exn_self" in generated and "Box::pin(exn_" in generated
    rejected = run(
        ["exn", "check", source, "--native", "--entry", "NativeActorWait.main/0", "--diagnostics", "json"],
        (), work, env,
    )
    assert rejected.returncode == 1, rejected
    diagnostic = json.loads(rejected.stderr)
    assert diagnostic["code"] == "EXN-TARGET" and "receive" in diagnostic["path"], diagnostic


def check_processes(sources, lifecycle, paths, work):
    env = {
        "PATH": os.environ["PATH"], "HOME": work, "LANG": "C.UTF-8",
        "ERL_FLAGS": "+S 2:2", "TOKIO_WORKER_THREADS": "2",
    }
    for key, source, entry, expected in [
        ("pid", sources / "pid.ex", "NativeActorPid", b"true\ntrue\ntrue\ntrue\nsame actor after suspension\n"),
        ("processes", sources / "processes.ex", "NativeActorProcesses", b"true\nfalse\ntrue\n192\n"),
        (
            "selective", sources / "selective.ex", "NativeSelective",
            b"earlier\nfirst\n17\nlater\nlast\nempty\ntimeout evaluated\ntimer expired after 2\ntimeout evaluated\n"
            b"matched with invalid timeout\ntimeout evaluated\ninvalid timeout after scan\n"
            b"retained after timeout\n128\nreply from child\nroot finished\n",
        ),
        ("lifecycle", lifecycle, "ExNativeActorLifecycle", b"worker ready\nhellohello\nworker stopped\n"),
    ]:
        elixir = run(["elixir", "-r", source, "-e", f"{entry}.main()"], (), work, env)
        executable = run([paths[key]["executable"]], (), work, env)
        assert elixir.returncode == 0 and elixir.stdout == expected, elixir
        assert executable.returncode == 0 and executable.stdout == elixir.stdout, executable
        graph = json.loads((Path(paths[key]["evidence"]) / "reachability.json").read_text())
        assert "tokio" in graph["dependencies"] and "erlang.self/0" in graph["adapters"], graph
        if key != "pid":
            spawn = "erlang.spawn/3" if key == "lifecycle" else "erlang.spawn/1"
            assert {spawn, "erlang.send/2"} <= graph["adapters"].keys(), graph
        if key in {"selective", "lifecycle"}:
            assert "selective-receive" in graph["capabilities"], graph


if __name__ == "__main__":
    sources = Path(sys.argv[1]).resolve()
    lifecycle = Path(sys.argv[2]).resolve()
    paths = json.loads(Path(sys.argv[3]).read_text())
    with tempfile.TemporaryDirectory(prefix="exnative-actor-wait-") as work:
        check(sources / "wait.ex", paths["wait"], work)
        check_processes(sources, lifecycle, paths, work)
    print("Actor identities, selective receives, timeouts, and bounded-stack transfers passed")
