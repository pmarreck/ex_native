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
        selected = b"nested float\n" if key == "fixed" else b"nested integer\n"
        bit_key = b"byte\n" if key == "fixed" else b"bits\n"
        expected = (
            prefix + f"{key}\nvalue\ndefault\n{value}\n{present_nil}\ntrue\ntrue\n42\nfalse\n{size}\n".encode() + suffix
            + selected + b"false\nno match\n" + selected + b"true\n"
            + b"map evaluated\npresent\npresent nil\ntrue\ntrue\nready\nmap evaluated\ntrue\n"
            + b"map evaluated\ninteger key\natom value\ntrue\nfloat key\nbinary value\nmap evaluated\nmatched updated map\n2\n3\n"
            + b"true\n" + bit_key + b"missing\nguard_matched\nguard_missed\n"
            + b"map evaluated\nelixir key\ntrue\nerlang key\nmap evaluated\ntrue\n"
            + b"true\nbits\nreplaced\ntruncated\n"
            + b"map evaluated\nupdate key\nupdate value\ntrue\nfalse\ntrue\ntrue\naccess default\ntrue\n"
            + b"map evaluated\nlookup key\nlookup default\ntrue\n2\nvisited\ntrue\n"
            + b"west\nabsent\nsouth\nabsent\n"
        )
        oracle = run("elixir", "-r", source, "-e", "TypedMaps.main()", "--", key, cwd=scratch, env=env)
        assert oracle == expected, (key, oracle)
        if paths:
            assert run(paths["executable"], key, cwd=scratch, env=env) == oracle, key


def check_map_updates(source, values, scratch, env):
    prefix = b"map evaluated\nupdate key\nupdate value\n"
    for fixture, entry, args, missing in [
        ("map-update", "missing", ("present",), None),
        ("map-update", "missing", (), b"1.0"),
        ("empty-map-update", "empty_update", (), b"{:vis, 1, 2}"),
    ]:
        commands = [["elixir", "-r", source, "-e", f"TypedMaps.{entry}()", "--", *args]]
        if fixture in values:
            commands.append([values[fixture]["executable"], *args])
        for command in commands:
            result = subprocess.run(command, cwd=scratch, env=env, capture_output=True, timeout=30)
            if missing is None:
                assert result.returncode == 0 and result.stdout == prefix + b"changed\n", result
            else:
                assert result.returncode == 1 and result.stdout == prefix, result
                banners = [line for line in result.stderr.splitlines() if line.startswith(b"** ")]
                assert banners == [b"** (KeyError) key " + missing + b" not found"], result


def check_collections(source, paths, scratch, env):
    prefix = b"0\n1\npayload\n42\nnone\nmissing\nevaluate default\nfirst\n\n"
    for args, first, length in [(("one", "two"), b"one", 2), ((), b"no arguments", 0)]:
        expected = (
            prefix + first + f"\n3\n0\n{length}\n".encode()
            + b"append left\nappend right\nnorth south west east\ntrue\ntrue\ntrue\ntrue\n"
            + (b"one two last\n" if args else b"empty last\n")
        )
        oracle = run("elixir", "-r", source, "-e", "TypedCollections.main()", "--", *args, cwd=scratch, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            assert run(paths["executable"], *args, cwd=scratch, env=env) == oracle, args


def check_sequence(source, paths, scratch, env):
    prefix = b"true\n" * 9 + b"list\nindex\n" + b"true\n" * 13 + b"element\ncount\ntrue\ntrue\nnegative count\n"
    for args, selected in [((), b"north"), ((str(2**100),), b"outside list"), ((str(-(2**100)),), b"outside list")]:
        oracle = run("elixir", "-r", source, "-e", "NativeListSequence.main()", "--", *args, cwd=scratch, env=env)
        assert oracle == prefix + selected + b"\nempty enumeration\n", (args, oracle)
        if paths:
            assert run(paths["executable"], *args, cwd=scratch, env=env) == oracle, args


def check_contracts(source, paths, scratch, env):
    oracle = run("elixir", "-r", source, "-e", "ContractValues.main()", cwd=scratch, env=env)
    assert oracle == b"contract\n1\n0\n", oracle
    if not paths:
        return
    assert run(paths["executable"], cwd=scratch, env=env) == oracle
    cases = [
        ("bad_argument", "EXN-TYPE-CONTRACT", 12, 18, "argument 1"),
        ("bad_result", "EXN-TYPE-CONTRACT", 22, 21, "return value"),
        ("bad_nested", "EXN-TYPE-CONTRACT", 24, 9, "[number() | atom()]"),
        ("unsupported", "EXN-TYPESPEC", 15, None, "reference()"),
        ("overload_entry", "EXN-TYPESPEC", 26, None, "overloaded @spec"),
        ("bad_map", "EXN-TYPE-CONTRACT", 38, 32, "%{optional(binary()) => [integer()]}"),
        ("unresolved", "EXN-TYPE-UNRESOLVED", 43, None, "read/1"),
    ]
    for entry, code, line, spec_line, detail in cases:
        result = subprocess.run(
            ["exn", "check", source, "--native", "--entry", f"ContractValues.{entry}/0", "--diagnostics", "json"],
            cwd=scratch, env=env, capture_output=True, timeout=30,
        )
        assert result.returncode == 1, (entry, result)
        error = json.loads(result.stderr.splitlines()[-1])
        assert error["code"] == code and detail in error["message"], error
        assert error["span"]["line"] == line and error["span"]["file"] == str(source), error
        assert error["path"][0] == f"ContractValues.{entry}/0", error
        if spec_line is not None:
            assert error["related"][0]["span"]["line"] == spec_line, error


def check_sign_contracts(source, paths, scratch, env):
    for args, final in [((), b"0\n"), (("17",), b"17\n"), (("-1",), b"negative argument\n")]:
        oracle = run("elixir", "-r", source, "-e", "ContractValues.signed_main()", "--", *args,
                     cwd=scratch, env=env)
        assert oracle == b"0\n1\n-9223372036854775809\n" + final, oracle
        if paths:
            assert run(paths["executable"], *args, cwd=scratch, env=env) == oracle
    if not paths:
        return

    for entry, detail in [("cached_sign_violation", "pos_integer()"),
                          ("nested_sign_violation", "{[non_neg_integer()]}"),
                          ("invalid_sign_result", "non_neg_integer()"),
                          ("branch_sign_violation", "non_neg_integer()"),
                          ("assignment_sign_violation", "non_neg_integer()"),
                          ("case_sign_violation", "non_neg_integer()"),
                          ("cleanup_sign_violation", "non_neg_integer()"),
                          ("rescued_sign_violation", "non_neg_integer()"),
                          ("comprehension_sign_violation", "[non_neg_integer()]"),
                          ("unary_sign_violation", "non_neg_integer()"),
                          ("unary_zero_violation", "pos_integer()")]:
        result = subprocess.run(
            ["exn", "check", source, "--native", "--entry", f"ContractValues.{entry}/0", "--diagnostics", "json"],
            cwd=scratch, env=env, capture_output=True, timeout=30,
        )
        assert result.returncode == 1, (entry, result)
        diagnostic = json.loads(result.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-TYPE-CONTRACT" and detail in diagnostic["message"], diagnostic
        assert diagnostic["path"][0] == f"ContractValues.{entry}/0", diagnostic
        assert diagnostic["related"][0]["message"] == "declared @spec", diagnostic
        if entry == "cached_sign_violation":
            assert diagnostic["span"]["line"] == 71 and "argument 1" in diagnostic["message"], diagnostic


def check_unchecked_sign(source, paths, scratch, env):
    for value in (-1, 2**62 + 5):
        args = (str(value),)
        oracle = run("elixir", "-r", source, "-e", "ContractValues.unchecked_sign()", "--", *args,
                     cwd=scratch, env=env)
        assert oracle == f"{value}\n{value * 2}\n1\n".encode(), oracle
        if paths:
            assert run(paths["executable"], *args, cwd=scratch, env=env) == oracle


def check_equality(source, paths, scratch, env):
    prefix = b"true\nfalse\ntrue\ntrue\ntrue\ntrue\nfalse\n"
    middle = b"false\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\nleft\nright\nfalse\n"
    for args, argv_equality, map_result in [
        (("hit",), b"true\n", b"yes\ntrue\n"),
        ((), b"false\n", b"no\nfalse\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "StructuralEquality.main()", "--", *args, cwd=scratch, env=env)
        assert oracle == prefix + argv_equality + middle + map_result, (args, oracle)
        if paths:
            assert run(paths["executable"], *args, cwd=scratch, env=env) == oracle, args


def check_structs(source, paths, scratch, env):
    expected = (
        b"0\ndefault\nElixir.NativeRecord\n7\ntrue\nfalse\nfalse\ntrue\ntrue\nfalse\nfalse\n"
        b"9\n10\nfirst\nsecond\n11\n"
    )
    oracle = run("elixir", "-r", source, "-e", "NativeStructs.main()", cwd=scratch, env=env)
    assert oracle == expected, oracle
    if not paths:
        return
    assert run(paths["executable"], cwd=scratch, env=env) == oracle
    for entry, code, detail in [
        ("missing", "EXN-FIELD", ".missing"),
        ("updated", "EXN-UNSUPPORTED", "struct update"),
    ]:
        result = subprocess.run(
            ["exn", "check", source, "--native", "--entry", f"NativeStructs.{entry}/0", "--diagnostics", "json"],
            cwd=scratch, env=env, capture_output=True, timeout=30,
        )
        assert result.returncode == 1, (entry, result)
        error = json.loads(result.stderr.splitlines()[-1])
        assert error["code"] == code and detail in error["message"], error
        assert error["span"]["file"] == str(source), error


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
    assert {fixture.stem for fixture in fixtures.glob("*.ex")} == {"maps", "collections", "contracts", "equality", "sequence", "structs"}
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
        check_map_updates(fixtures / "maps.ex", values, scratch, env)
        check_collections(fixtures / "collections.ex", values.get("collections"), scratch, env)
        check_sequence(fixtures / "sequence.ex", values.get("sequence"), scratch, env)
        check_contracts(fixtures / "contracts.ex", values.get("contracts"), scratch, env)
        check_sign_contracts(fixtures / "contracts.ex", values.get("sign-contracts"), scratch, env)
        check_unchecked_sign(fixtures / "contracts.ex", values.get("unchecked-sign"), scratch, env)
        check_equality(fixtures / "equality.ex", values.get("equality"), scratch, env)
        check_structs(fixtures / "structs.ex", values.get("structs"), scratch, env)
    if values:
        check_graph(values["maps"], {"typed-map"})
        check_graph(values["collections"], {"typed-list", "typed-tuple"})
        check_graph(values["contracts"], {"typed-tuple", "stdout"})
        check_graph(values["equality"], {"comparison", "typed-list", "typed-map", "typed-tuple"})
        check_graph(values["structs"], {"typed-struct"})
    print("Typed value and native contract checks passed")
