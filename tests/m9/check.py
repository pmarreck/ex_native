import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def check(source, executable, evidence, work):
    env = {
        "PATH": os.environ["PATH"], "HOME": work, "LANG": "C.UTF-8",
        "ERL_FLAGS": "+S 2:2", "TOKIO_WORKER_THREADS": "2",
    }
    oracle = subprocess.run(
        ["elixir", "-r", source, "-e", "NativeActorReferences.main()"],
        cwd=work, env=env, capture_output=True, timeout=20,
    )
    native = subprocess.run([executable], cwd=work, env=env, capture_output=True, timeout=20)
    assert oracle.returncode == 0 and oracle.stdout == b"true\ntrue\ntrue\ntrue\ntrue\nmatched reference\n", oracle
    assert native.returncode == 0 and native.stdout == oracle.stdout, native
    graph = json.loads((evidence / "reachability.json").read_text())
    assert {"erlang.make_ref/0", "Process.alive?/1", "Kernel.is_reference/1"} <= graph["adapters"].keys(), graph


if __name__ == "__main__":
    source, executable, evidence = (Path(value).resolve() for value in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix="exnative-references-") as work:
        check(source, executable, evidence, work)
    print("Local actor reference identity, mailbox pins, and liveness passed")
