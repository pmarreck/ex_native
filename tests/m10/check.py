import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def run(command, work, env):
    return subprocess.run(
        command, cwd=work, env=env, capture_output=True, timeout=20,
    )


def check(compiler, source, executable, work):
    env = {
        "PATH": os.environ["PATH"], "HOME": work, "LANG": "C.UTF-8",
        "ERL_FLAGS": "+S 2:2", "TOKIO_WORKER_THREADS": "2",
    }
    oracle = ["elixir", "-r", source, "-e", "Logger.configure(level: :none); NativeSupervisorOracle.main()", "--"]
    initial = b"started first\nstarted second\nstarted third\n"
    shutdown = b"stopping third\nstopping first\nrestart intensity reached\n"
    traces = {
        "one_for_one": initial + b"started second\n" + shutdown,
        "one_for_all": initial + b"stopping third\nstopping first\n" + initial + shutdown,
        "rest_for_one": initial + b"stopping third\nstarted second\nstarted third\n" + shutdown,
        "policies": initial + b"started second\nstarted first\nnon-restarting children stopped\n"
                    b"stopping first\nparent stopped supervisor\n",
        "rollback": b"started first\nstopping first\nreturned startup failure\n",
        "window": b"started first\n" * 3 + b"expired attempt was replaced\n",
        "nested": b"started leaf\nstarted leaf\nnested shutdown escalated\n",
        "service": b"started first\nstarted second\n42\nservice failed\nstarted first\n99\n7\n"
                   b"stopping second\nstopping first\nservice stopped\n",
        "deadlines": b"started graceful\nstarted immediate\nimmediate kill\nshutdown delivered\n"
                     b"deadline kill\ndeadline shutdown completed\n",
    }
    for mode, expected in traces.items():
        beam = run([*oracle, mode], work, env)
        built = run([executable, mode], work, env)
        assert beam.returncode == built.returncode == 0 and beam.stderr == built.stderr == b"", (mode, beam, built)
        assert beam.stdout == built.stdout == expected, (mode, beam, built)

    beam = run([
        "elixir", "-r", source, "-e",
        "IO.inspect(NativeSupervisorOracle.duplicate())",
    ], work, env)
    assert beam.returncode == 1 and beam.stdout == b"", beam
    assert b"more than one child specification has the id: :duplicate" in beam.stderr, beam.stderr
    for entry, target, code, message in [
        ("duplicate", "actor", "EXN-SUPERVISOR", "duplicate child ID"),
        ("empty", "native", "EXN-TARGET", "Supervisor.start_link/2 requires the actor target"),
    ]:
        result = run([
            compiler, "check", source, "--entry", f"NativeSupervisorOracle.{entry}/0",
            f"--{target}", "--diagnostics", "json",
        ], work, env)
        assert result.returncode == 1 and result.stdout == b"", result
        diagnostic = json.loads(result.stderr.splitlines()[-1])
        assert diagnostic["code"] == code and diagnostic["message"] == message, diagnostic


if __name__ == "__main__":
    compiler, source, executable = (Path(arg).resolve() for arg in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix="exnative-supervision-") as work:
        check(compiler, source, executable, work)
    print("Supervisor startup, ordered restart strategies, and shutdown matched Elixir")
