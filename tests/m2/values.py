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


def check(source, paths, scratch):
    home = scratch / "home"
    home.mkdir(mode=0o700)
    env = {
        "PATH": os.environ["PATH"],
        "HOME": str(home),
        "ERL_FLAGS": "+S 2:2",
        "LANG": "C.UTF-8",
    }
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
    if paths:
        build = Path(paths["evidence"])
        manifest = tomllib.loads((build / "Cargo.toml").read_text())
        assert not manifest.get("dependencies"), manifest
        graph = json.loads((build / "cargo-metadata.json").read_text())
        assert [package["name"] for package in graph["packages"]] == ["exnative-application"]
        report = json.loads((build / "reachability.json").read_text())
        assert report["dependencies"] == []
        assert "typed-map" in report["capabilities"]


if __name__ == "__main__":
    path = Path(sys.argv[1]).resolve()
    values = json.loads(Path(sys.argv[2]).read_text())["maps"] if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix="exnative-values-") as work:
        check(path, values, Path(work))
    print("Typed map checks passed")
