import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib


def run(*command, cwd, env):
    result = subprocess.run(command, cwd=cwd, env=env, capture_output=True, timeout=30)
    assert result.returncode == 0, result.stderr.decode(errors="replace")
    return result.stdout


def check_maps(source, paths, scratch, env):
    prefix = b"4\ninteger\nfloat\npositive_zero\nnegative_zero\nfalse\ndifferent\n"
    suffix = b"empty\nfalse\nduplicate\nduplicate\n2\n"
    for key, value, present_nil, size in [("fresh key", "", "true", "2"), ("fixed", "present", "false", "1")]:
        expected = (
            prefix + f"{key}\nvalue\ndefault\n{value}\n{present_nil}\ntrue\ntrue\n42\nfalse\n{size}\n".encode() + suffix
        )
        oracle = run("elixir", "-r", source, "-e", "TypedMaps.main()", "--", key, cwd=scratch, env=env)
        assert oracle == expected, (key, oracle)
        if paths:
            assert run(paths["executable"], key, cwd=scratch, env=env) == oracle, key


def check_collections(source, paths, scratch, env):
    prefix = b"0\n1\npayload\n42\nnone\nmissing\nevaluate default\nfirst\n\n"
    for args, first, length in [(("one", "two"), b"one", 2), ((), b"no arguments", 0)]:
        expected = prefix + first + f"\n3\n0\n{length}\n".encode()
        oracle = run("elixir", "-r", source, "-e", "TypedCollections.main()", "--", *args, cwd=scratch, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            assert run(paths["executable"], *args, cwd=scratch, env=env) == oracle, args


def check_graph(paths, capabilities):
    build = Path(paths["evidence"])
    manifest = tomllib.loads((build / "Cargo.toml").read_text())
    assert not manifest.get("dependencies"), manifest
    graph = json.loads((build / "cargo-metadata.json").read_text())
    assert [package["name"] for package in graph["packages"]] == ["exnative-application"]
    report = json.loads((build / "reachability.json").read_text())
    assert report["dependencies"] == []
    assert capabilities <= report["capabilities"].keys(), report


if __name__ == "__main__":
    fixtures = Path(sys.argv[1]).resolve()
    values = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else {}
    with tempfile.TemporaryDirectory(prefix="exnative-values-") as work:
        scratch = Path(work)
        home = scratch / "home"
        home.mkdir(mode=0o700)
        env = {
            "PATH": os.environ["PATH"],
            "HOME": str(home),
            "ERL_FLAGS": "+S 2:2",
            "LANG": "C.UTF-8",
        }
        check_maps(fixtures / "maps.ex", values.get("maps"), scratch, env)
        check_collections(fixtures / "collections.ex", values.get("collections"), scratch, env)
    if values:
        check_graph(values["maps"], {"typed-map"})
        check_graph(values["collections"], {"typed-list", "typed-tuple"})
    print("Typed map, tuple, and list checks passed")
