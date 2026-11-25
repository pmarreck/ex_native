import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import tomllib


APPLICATIONS = {
    "hello": ("Hello.main/0", b"hello world\n"),
    "pruned": ("Hello.main/0", b"hello world\n"),
    "puts": ("PutCases.main/0", "café\nready\n-47\n\nend\n\nleft\0right\n\ninner\nok\n".encode()),
    "calls": ("Calls.main/0", b"from a cross-module call\n"),
    "defaults": ("Defaults.main/0", b"from a default argument\nfrom an explicit argument\n"),
    "sigil": ("NativeSigil.main/0", "CAFÉ\n".encode()),
}


def run(*command, cwd, status=0, env=None):
    result = subprocess.run(command, cwd=cwd, env=env, capture_output=True, timeout=60)
    if result.returncode != status:
        raise AssertionError(f"{command}: status {result.returncode}\n{result.stderr.decode(errors='replace')}")
    return result


def compiler(command, fixture, entry, *flags, cwd, status=0):
    return run(
        "exnative", command, fixture, "--entry", entry, "--target", "native", *flags,
        cwd=cwd, status=status,
    )


def check_exchange(frontend, scratch):
    source = scratch / "wire.ex"
    source.write_text(
        'defmodule NativeWireFixture do\n  IO.puts("capture output")\n'
        '  def main, do: {:tag, 9007199254740993, -0.0, <<0, 255>>, :"::"}\nend\n'
    )
    scripts = ("capture", "bindings", "closures", "enumerable_delegates", "exchange")
    loads = [option for name in scripts for option in ("-r", frontend / f"{name}.exs")]
    packets = []
    for label in ("first", "second"):
        frame = scratch / f"{label}.frame"
        result = run("elixir", *loads, frontend / "main.exs", source, frame, cwd=scratch)
        assert result.stdout == b"capture output\n" and result.stderr == b"", result
        data = frame.read_bytes()
        magic, version, length = struct.unpack(">4sHI", data[:10])
        assert (magic, version, length) == (b"EXNF", 1, len(data) - 10)
        packets.append(data)
    assert packets[0] == packets[1], "the same source produced different exchange bytes"
    packet = json.loads(packets[0][10:])
    assert packet["status"] == "ok" and packet["diagnostics"] == [], packet
    definition, = packet["functions"]
    assert (definition["module"], definition["name"], definition["arity"]) == ("NativeWireFixture", "main", 0)
    body = definition["implementation"]["body"]
    assert body["span"]["file"] == str(source) and body["span"]["line"] == 3, body
    assert body["node"]["kind"] == "tuple", body
    assert [item["node"] for item in body["node"]["items"]] == [
        {"kind": "atom", "value": "tag"},
        {"kind": "integer", "decimal": "9007199254740993"},
        {"kind": "float", "bits": "8000000000000000"},
        {"kind": "binary", "hex": "00ff"},
        {"kind": "atom", "value": "::", "inspected": ':"::"'},
    ], body


def tests(fixtures, paths, baseline, frontend, scratch):
    check_exchange(frontend, scratch)
    evidence = {}
    assert set(paths) == set(APPLICATIONS)
    assert {source.stem for source in fixtures.glob("*.ex")} == set(paths) | {
        "actor", "unsupported", "duplicate-default",
    }
    for name, (entry, expected) in APPLICATIONS.items():
        source = fixtures / f"{name}.ex"
        module = entry.split(".")[0]
        oracle = run("elixir", "-r", source, "-e", f"{module}.main()", cwd=scratch)
        app = Path(paths[name]["executable"])
        deploy_env = {"PATH": "/unavailable", "LC_ALL": "C"}
        built = run(app, cwd=scratch, env=deploy_env)
        assert oracle.stdout == expected, (name, oracle.stdout)
        assert built.stdout == oracle.stdout and not built.stderr, (name, built.stdout, built.stderr)
        headers = run("readelf", "-hlWd", app, cwd=scratch).stdout
        assert b"Advanced Micro Devices X86-64" in headers, headers
        assert not re.search(rb"\b(?:INTERP|NEEDED|RPATH|RUNPATH)\b", headers), headers
        binary = app.read_bytes()
        assert b"/nix/store/" not in binary, name
        build = Path(paths[name]["evidence"])
        manifest = tomllib.loads((build / "Cargo.toml").read_text())
        assert not manifest.get("dependencies"), manifest
        meta = json.loads((build / "cargo-metadata.json").read_text())
        package, = meta["packages"]
        assert package["name"] == "exnative-application", package
        only_node, = meta["resolve"]["nodes"]
        assert only_node["id"] == package["id"], only_node
        assert not only_node["deps"] and not only_node["features"], only_node
        records = [json.loads(line) for line in (build / "cargo-build.jsonl").read_text().splitlines()]
        events = [event for event in records if event["reason"] == "compiler-artifact"]
        compiled, = events
        assert compiled["package_id"] == package["id"] and not compiled["fresh"], events
        reachability = json.loads((build / "reachability.json").read_text())
        assert reachability["entry"] == entry and reachability["dependencies"] == [], reachability
        assert reachability["capabilities"] == {"stdout": reachability["adapters"]["IO.puts/1"] + ["stdout"]}
        assert reachability["adapters"]["IO.puts/1"][0] == entry
        assert not compiler("check", source, entry, cwd=scratch).stdout
        report = compiler("explain-reachability", source, entry, cwd=scratch)
        assert json.loads(report.stdout) == reachability, report.stdout
        source_map = json.loads((build / "source-map.json").read_text())
        lines = (build / "main.rs").read_text().splitlines()
        assert source_map and all(
            1 <= entry["generated_line"] <= len(lines)
            and entry["source"]["file"].endswith(f"{name}.ex")
            and 1 <= entry["source"]["line"]
            and entry["node"]
            for entry in source_map
        ), source_map
        evidence[name] = {"bytes": len(binary), "compiled_packages": [package["name"]], "features": []}

    hello = Path(paths["hello"]["executable"])
    pruned = Path(paths["pruned"]["executable"])
    assert hello.read_bytes() == pruned.read_bytes()
    hello_rust = (Path(paths["hello"]["evidence"]) / "main.rs").read_bytes()
    pruned_rust = (Path(paths["pruned"]["evidence"]) / "main.rs").read_bytes()
    assert hello_rust == pruned_rust
    for word in (b"spawn", b"tokio", b"ibig", b"unreachable", b"puts_integer", b"puts_atom",
                 b"pcre2_compile_8", b"unicode_segmentation", b"split_words", b"exnative_float_short"):
        assert word not in hello_rust, word
    pruned_report = json.loads((Path(paths["pruned"]["evidence"]) / "reachability.json").read_text())
    assert pruned_report["excluded_functions"] == [
        "Hello.unreachable/0", "UnreachedText.float/1", "UnreachedText.graphemes/0", "UnreachedText.regex/0",
        "UnreachedText.words/0",
    ], pruned_report
    baseline_bytes = (baseline / "bin/handwritten-hello").stat().st_size
    budget = max(32_768, baseline_bytes // 4)
    overhead = hello.stat().st_size - baseline_bytes
    assert overhead <= budget, (overhead, budget)

    actor = compiler(
        "check", fixtures / "actor.ex", "ActorCase.main/0", "--diagnostics", "json", cwd=scratch, status=1,
    )
    diagnostic = json.loads(actor.stderr)
    assert diagnostic["code"] == "EXN-TARGET", diagnostic
    assert diagnostic["path"][:2] == ["ActorCase.main/0", "ActorCase.worker/0"]
    assert diagnostic["path"][-1] == "actors"
    assert diagnostic["span"]["line"] == 3 and diagnostic["span"]["column"] > 1, diagnostic

    compiler("check", fixtures / "unsupported.ex", "Unsupported.finite_list/0", cwd=scratch)
    unsupported = compiler(
        "check", fixtures / "unsupported.ex", "Unsupported.main/0", "--diagnostics", "json",
        cwd=scratch, status=1,
    )
    diagnostic = json.loads(unsupported.stderr)
    assert diagnostic["code"] == "EXN-UNSUPPORTED", diagnostic
    assert "prepending to a recursive list" in diagnostic["message"], diagnostic
    assert diagnostic["span"]["line"] == 6 and diagnostic["path"] == ["Unsupported.main/0"], diagnostic
    invalid = scratch / "invalid.ex"
    invalid.write_text("defmodule Broken do\n  def main, do: :ok\n  def uncalled, do: missing()\nend\n")
    failure = compiler("check", invalid, "Broken.main/0", "--diagnostics", "json", cwd=scratch, status=1)
    diagnostics = [json.loads(line) for line in failure.stderr.splitlines()]
    assert any(
        entry["code"] == "EXN-SOURCE" and entry["severity"] == "error"
        and entry["span"]["line"] == 3 and entry["span"]["column"] == 21
        and entry["span"]["end_line"] == 3 and entry["span"]["end_column"] == 28
        and "missing/0" in entry["message"]
        for entry in diagnostics
    ), diagnostics
    human = compiler("check", invalid, "Broken.main/0", cwd=scratch, status=1)
    assert b"3 |   def uncalled, do: missing()" in human.stderr, human.stderr
    assert b"  |                     ^^^^^^^" in human.stderr, human.stderr
    assert b"\x1b[" not in human.stderr, human.stderr
    deprecation = scratch / "deprecated-sigil.ex"
    deprecation.write_text(
        "defmodule DeprecatedSigil do\n  def main, do: :ok\n"
        "  def regex, do: ~R/item/\nend\n"
    )
    warning = compiler("check", deprecation, "DeprecatedSigil.main/0", "--diagnostics", "json", cwd=scratch)
    assert any(
        entry["severity"] == "warning" and "~R/.../ is deprecated" in entry["message"]
        and entry["span"]["file"] == str(deprecation) and entry["span"]["line"] == 3
        for entry in map(json.loads, warning.stderr.splitlines())
    ), warning.stderr
    duplicate_default = fixtures / "duplicate-default.ex"
    reference = run("elixir", "-r", duplicate_default, "-e", ":ok", cwd=scratch, status=1)
    assert b"defines defaults multiple times" in reference.stderr, reference.stderr
    failure = compiler(
        "check", duplicate_default, "DuplicateDefault.main/0", "--diagnostics", "json", cwd=scratch, status=1,
    )
    assert any(
        entry["code"] == "EXN-SOURCE" and entry["span"]["line"] == 4
        and "defines defaults multiple times" in entry["message"]
        for entry in map(json.loads, failure.stderr.splitlines())
    ), failure.stderr
    macro_failure = scratch / "macro-failure.ex"
    macro_failure.write_text(
        'defmodule RaiseMacro do\n  defmacro explode, do: raise("expansion failed")\nend\n'
        'defmodule BrokenExpansion do\n  require RaiseMacro\n'
        '  def main, do: RaiseMacro.explode()\nend\n'
    )
    failure = compiler(
        "check", macro_failure, "BrokenExpansion.main/0", "--diagnostics", "json", cwd=scratch, status=1,
    )
    assert any(
        entry["code"] == "EXN-SOURCE" and "expansion failed" in entry["message"]
        for entry in map(json.loads, failure.stderr.splitlines())
    ), failure.stderr
    assert run("exnative", "check", cwd=scratch, status=2).stderr.startswith(b"error[EXN-INVOCATION]")
    about = run("exnative", "--about", cwd=scratch, env=os.environ | {"PF": "mswin-arm64"}).stdout
    assert about.count(b"\n") == 1 and b"PF=linux-amd64 VARIANT=musl" in about, about

    # Output from compile-time code must travel on a different channel than
    # the framed exchange and must never reach the generated executable.
    chatter = scratch / "chatter.ex"
    chatter.write_text('defmodule Chat do\n  IO.puts("compile phase")\n  def main, do: IO.puts("run phase")\nend\n')
    emitted = scratch / "emitted"
    result = compiler(
        "emit-rust", chatter, "Chat.main/0", "--out-dir", emitted, "--diagnostics", "json", cwd=scratch,
    )
    assert not result.stdout and "compile phase" in json.loads(result.stderr)["message"], result.stderr
    assert (emitted / "Cargo.toml").exists() and (emitted / "src/main.rs").exists()
    sentinel = emitted / "do-not-overwrite"
    sentinel.write_text("keep")
    compiler("emit-rust", chatter, "Chat.main/0", "--out-dir", emitted, cwd=scratch, status=1)
    assert sentinel.read_text() == "keep"
    return {"applications": evidence, "baseline_bytes": baseline_bytes, "overhead_bytes": overhead, "budget_bytes": budget}


def main():
    fixtures, path_file, m0, frontend, out = map(Path, sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix="exnative-m1-") as work:
        scratch = Path(work)
        for key in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"):
            directory = scratch / key
            directory.mkdir(mode=0o700)
            os.environ[key] = str(directory)
        evidence = tests(fixtures, json.loads(path_file.read_text()), m0, frontend, scratch)
    out.mkdir()
    (out / "report.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print("ExNative M1 compiler and differential fixtures passed")


if __name__ == "__main__":
    main()
