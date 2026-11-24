import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def run(*args, root, env):
    result = subprocess.run(args, cwd=root, env=env, capture_output=True, timeout=30)
    assert result.returncode == 0, result.stderr.decode(errors="replace")
    return result.stdout


def check(source, paths, root, env):
    prefix = b"true\ntrue\n5\n-1234\nbit mismatch\nbit mismatch\n-9223372036854775808\n"
    for args, decoded in [((), b"0\n"), (("A",), b"65\n"), (("AB",), b"2\n266\n0\n"),
                          (("ABC",), b"binary mismatch\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeBitFields.main()", "--", *args, root=root, env=env)
        assert oracle == prefix + decoded, (args, oracle)
        if paths:
            assert run(paths["segments"]["executable"], *args, root=root, env=env) == oracle

    widths = run("elixir", "-r", source, "-e", "NativeBitFields.widths()", root=root, env=env)
    assert widths == b"true\n" * (17 * 8 * 2 * 2), widths
    if paths:
        assert run(paths["widths"]["executable"], root=root, env=env) == widths
        for app in paths.values():
            report = json.loads((Path(app["evidence"]) / "reachability.json").read_text())
            assert report["dependencies"] == []
            assert "bit-segments" in report["capabilities"]


if __name__ == "__main__":
    source = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix="exnative-bit-segments-") as scratch:
        root = Path(scratch)
        env = {"PATH": os.environ["PATH"], "HOME": str(root), "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2"}
        check(source, paths, root, env)
    print("Fixed binary and bitstring segment checks passed")
