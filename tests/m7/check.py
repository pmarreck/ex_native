import json
import os
from pathlib import Path
import re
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


def check_specialization(source, paths, cwd, env):
    evidence = Path(paths["specialization"]["evidence"])
    report = json.loads((evidence / "reachability.json").read_text())
    entry = "NativePrunedLayouts.main/0"
    extend = "NativePrunedLayouts.extend/2"
    assert entry in report["functions"], report
    assert extend not in report["functions"] and extend not in report["excluded_functions"], report
    specialized = [name for name in report["functions"] if name.startswith("NativePrunedLayouts.extend$native")]
    assert len(specialized) == 1 and len(report["functions"]) == 2, report
    assert report["functions"][specialized[0]] == [entry, extend], report

    generated = (evidence / "main.rs").read_text()
    assert len(re.findall(r"^fn exn_\d+\(", generated, re.MULTILINE)) == 2
    mappings = json.loads((evidence / "source-map.json").read_text())
    lines = generated.splitlines()
    assert any(
        item["node"] == entry
        and re.match(r"^fn exn_\d+\(", lines[item["generated_line"] - 1])
        for item in mappings
    ), mappings
    executable = Path(paths["specialization"]["executable"])
    for args, expected in [((), b"0\n0\n"), (("ab", "c", ""), b"3\n3\n"), (("é",), b"2\n1\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativePrunedLayouts.main()", "--", *args, cwd=cwd, env=env)
        assert oracle == expected, oracle
        assert run(executable, *args, cwd=cwd, env=env) == oracle


def check_actors(source, paths, cwd, env):
    original = paths["actor-original"]
    expanded = paths["actor-expanded"]
    for name in ("main.rs", "Cargo.toml", "Cargo.lock"):
        assert (Path(original["evidence"]) / name).read_bytes() == (Path(expanded["evidence"]) / name).read_bytes(), name
    assert Path(original["executable"]).read_bytes() == Path(expanded["executable"]).read_bytes()
    oracle = run("elixir", "-r", source, "-e", "NativePrunedActor.main()", cwd=cwd, env=env)
    assert oracle == run(expanded["executable"], cwd=cwd, env=env) == b"reached worker\n"

    baseline, extended = (
        json.loads((Path(application["evidence"]) / "reachability.json").read_text())
        for application in (original, expanded)
    )
    for key in ("functions", "adapters", "capabilities", "dependencies"):
        assert extended[key] == baseline[key], key
    assert extended["dependencies"] == ["tokio"], extended
    assert "NativeUnreachedActor.main/0" in extended["excluded_functions"], extended

    reached = json.loads(run(
        "exn", "explain-reachability", source, "--actor", "--entry", "NativeUnreachedActor.main/0",
        cwd=cwd, env=env,
    ))
    assert set(reached["dependencies"]) == {"tokio", "ibig", "pcre2", "unicode-segmentation"}, reached


if __name__ == "__main__":
    source = Path(sys.argv[1]).resolve()
    specialization = Path(sys.argv[2]).resolve()
    paths = json.loads(Path(sys.argv[3]).read_text())
    with tempfile.TemporaryDirectory(prefix="exnative-pruning-") as work:
        env = {"PATH": os.environ["PATH"], "HOME": work, "ERL_FLAGS": "+S 2:2", "LANG": "C.UTF-8"}
        check(source / "collectable.ex", paths, work, env)
        check_specialization(specialization, paths, work, env)
        check_actors(source / "actors.ex", paths, work, env)
    print("Expanded native and actor reachability and pruning checks passed")
