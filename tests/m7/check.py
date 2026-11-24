import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def run(*command, cwd, env):
    result = subprocess.run(command, cwd=cwd, env=env, capture_output=True, timeout=30)
    assert result.returncode == 0, result.stderr.decode(errors="replace")
    return result.stdout


def check(source, paths, cwd, env):
    original = Path(paths["original"]["evidence"])
    expanded = Path(paths["expanded"]["evidence"])
    for name in ("main.rs", "Cargo.toml", "Cargo.lock"):
        assert (original / name).read_bytes() == (expanded / name).read_bytes(), name

    original_app = Path(paths["original"]["executable"])
    expanded_app = Path(paths["expanded"]["executable"])
    assert original_app.read_bytes() == expanded_app.read_bytes()
    args = ("before", "skip", "after")
    oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.filtering()", "--", *args, cwd=cwd, env=env)
    assert oracle.endswith(b"before|after\n"), oracle
    assert run(expanded_app, *args, cwd=cwd, env=env) == oracle

    baseline = json.loads((original / "reachability.json").read_text())
    report = json.loads((expanded / "reachability.json").read_text())
    for key in ("functions", "adapters", "capabilities", "dependencies"):
        assert report[key] == baseline[key], key
    assert report["dependencies"] == []
    assert any(function.startswith("Enumerable.NativeGuardedSource.__exnative_enumerable_source_")
               for function in report["functions"]), report
    assert "NativeCustomCollection.filtering_callback/0" in report["functions"]
    assert {"NativeUnreachedEnumerable.main/0", "NativeUnreachedEnumerable.loop/1",
            "Enumerable.NativeUnreachedEnumerable.reduce/3"} <= set(report["excluded_functions"])

    reached = json.loads(run(
        "exn", "explain-reachability", source, "--native", "--entry", "NativeUnreachedEnumerable.main/0",
        cwd=cwd, env=env,
    ))
    assert any(function.startswith("Enumerable.NativeUnreachedEnumerable.__exnative_enumerable_source_")
               for function in reached["functions"]), reached
    assert set(reached["dependencies"]) == {"ibig", "pcre2", "unicode-segmentation"}, reached


if __name__ == "__main__":
    source = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text())
    with tempfile.TemporaryDirectory(prefix="exnative-pruning-") as work:
        env = {"PATH": os.environ["PATH"], "HOME": work, "ERL_FLAGS": "+S 2:2", "LANG": "C.UTF-8"}
        check(source, paths, work, env)
    print("Expanded native reachability and pruning checks passed")
