import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def run(*args, root, env, status=0):
    result = subprocess.run(args, cwd=root, env=env, capture_output=True, timeout=30)
    assert result.returncode == status, (args, result.stderr.decode(errors="replace"))
    return result


def check(source, paths, root, env):
    suffix = b"zero\npositive\nguard fallthrough\nvalue\nrepeated variable\ntuple fallthrough\nnegative zero\npositive zero\n"
    controls = [
        ((), b"empty"),
        (("literal",), b"matched binary literal"),
        (("pin",), b"matched pin"),
        (("guard",), b"guarded"),
        (("fallback",), b"fallback"),
    ]
    for args, selected in controls:
        oracle = run("elixir", "-r", source, "-e", "NativeCase.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == b"subject\n" + selected + b"\n" + suffix, (args, oracle.stdout)
        if paths:
            assert run(paths["case"]["executable"], *args, root=root, env=env).stdout == oracle.stdout

    oracle = run("elixir", "-r", source, "-e", "NativeCase.missing()", root=root, env=env, status=1)
    assert oracle.stdout == b"before\n" and b"(CaseClauseError)" in oracle.stderr and b":miss" in oracle.stderr
    segment = run("elixir", "-r", source, "-e", "NativeCase.segment()", root=root, env=env).stdout
    assert segment == b"65\n"
    if not paths:
        return

    native = run(paths["missing"]["executable"], root=root, env=env, status=1)
    assert native.stdout == oracle.stdout
    assert b"(CaseClauseError)" in native.stderr and b":miss" in native.stderr
    assert run(paths["segment"]["executable"], root=root, env=env).stdout == segment

    for app in paths.values():
        report = json.loads((Path(app["evidence"]) / "reachability.json").read_text())
        assert report["dependencies"] == []
        assert "ordered-case" in report["capabilities"]

    result = run(
        "exn", "check", source, "--native", "--entry", "NativeCase.variable_segment/0",
        "--diagnostics", "json", root=root, env=env, status=1,
    )
    diagnostic = json.loads(result.stderr.splitlines()[-1])
    assert diagnostic["code"] == "EXN-PATTERN", diagnostic
    assert "dynamic bit segment size" in diagnostic["message"], diagnostic
    assert diagnostic["span"]["file"] == str(source), diagnostic


if __name__ == "__main__":
    source = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix="exnative-case-") as scratch:
        root = Path(scratch)
        env = {"PATH": os.environ["PATH"], "HOME": str(root), "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2"}
        check(source, paths, root, env)
    print("Ordered case checks passed")
