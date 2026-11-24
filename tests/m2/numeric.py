import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib


def lines(*values):
    return "".join(f"{value}\n" for value in values).encode()


HUGE = 1 << 128
CASES = {
    "bitwise": (
        "BoundedBitwise",
        lines(1, 9, 11, -12, -1, (1 << 63) - 1, -(1 << 63), -2, -2, 20, 0, -1, 0),
        0,
        False,
    ),
    "bitwise-big": (
        "BigBitwise",
        lines(1 << 63, HUGE + 3, -HUGE - 1, HUGE, -HUGE + 1, -2, 2, -1, 0, 0, 0, 1, "before limit"),
        1,
        True,
    ),
    "bounded": (
        "BoundedIntegers",
        lines(
            2, (1 << 63) - 2, 42, 42, 42, -31, 63, 4, -4, -4, 4,
            9, 9, -9, -9, 0, 4, -5, -5, 4, 9, -2, 2, -9, 0,
        ),
        0,
        False,
    ),
    "promotion": (
        "PromotedIntegers",
        lines(
            1 << 63, -(1 << 63) - 1, 3037000500 ** 2,
            1 << 63, 1 << 63, 1 << 63, 0, (1 << 63) - 2,
            HUGE, 2 * HUGE, -2 * HUGE, -3 * HUGE,
            -(HUGE // 3), -(HUGE % 3), HUGE // -3, -HUGE // -3, HUGE % -3, -HUGE % 3,
            "true", "false", "true", "true", "true", "true", "large", "demoted", "true", "false",
        ),
        0,
        True,
    ),
    "comparison": (
        "ScalarComparisons",
        lines(
            "true", "false", "true", "true", "false", "true", "true", "false",
            "true", "true", "true", "true", "true", "true", "true", "true",
            "true", "true", "true", "true", "true", "left", "right", "false",
        ),
        0,
        False,
    ),
    "float": ("FloatArithmetic", lines(*(["true"] * 13)), 0, False),
    "float-big": ("FloatBigArithmetic", lines(*(["true"] * 5), "right"), 1, True),
    "float-overflow": ("FloatOverflow", b"before\n", 1, False),
    "float-zero": ("FloatZeroDivisor", b"before\n", 1, False),
    "radix": (
        "RadixConversions",
        lines("FF", "-Z", "-" + format(1 << 63, "b"), 42, 0, 42, 171, 0, -(1 << 63)),
        0,
        False,
    ),
    "radix-big": (
        "RadixBigConversions",
        lines("-80000000000000000000000000000000", HUGE, HUGE),
        0,
        True,
    ),
    "radix-invalid": ("RadixInvalidText", b"before\n", 1, True),
    "radix-base": ("RadixInvalidBase", b"before\n", 1, False),
    "zero": ("ZeroDivisor", b"before\n", 1, False),
    "zero-big": ("BigZeroDivisor", b"before\n", 1, True),
}


def run(*command, cwd, status):
    result = subprocess.run(command, cwd=cwd, capture_output=True, timeout=30)
    if result.returncode != status:
        raise AssertionError(f"{command}: status {result.returncode}\n{result.stderr.decode(errors='replace')}")
    return result


def check(fixtures, paths, scratch):
    assert {fixture.stem for fixture in fixtures.glob("*.ex")} == set(CASES)
    if paths is not None:
        assert set(paths) == set(CASES)
    for name, (module, expected, status, bigint) in CASES.items():
        source = fixtures / f"{name}.ex"
        exception = {
            "bitwise-big": b"SystemLimitError",
            "radix-base": b"ArgumentError",
            "radix-invalid": b"ArgumentError",
        }.get(name, b"ArithmeticError")
        oracle = run("elixir", "-r", source, "-e", f"{module}.main()", cwd=scratch, status=status)
        assert oracle.stdout == expected, (name, oracle.stdout, expected)
        if status:
            assert exception in oracle.stderr, oracle.stderr
        if paths is None:
            continue
        actual = run(paths[name]["executable"], cwd=scratch, status=status)
        assert actual.stdout == oracle.stdout, (name, actual.stdout, oracle.stdout)
        if status:
            assert exception in actual.stderr and b"panicked" not in actual.stderr, actual.stderr
        else:
            assert not actual.stderr, actual.stderr
        evidence = Path(paths[name]["evidence"])
        manifest = tomllib.loads((evidence / "Cargo.toml").read_text())
        assert set(manifest.get("dependencies", {})) == ({"ibig"} if bigint else set())
        metadata = json.loads((evidence / "cargo-metadata.json").read_text())
        names = {package["id"]: package["name"] for package in metadata["packages"]}
        resolve = metadata["resolve"]["nodes"]
        compiled = {
            names[record["package_id"]]
            for record in map(json.loads, (evidence / "cargo-build.jsonl").read_text().splitlines())
            if record["reason"] == "compiler-artifact" and not record["fresh"]
        }
        expected_packages = {"exnative-application"}
        if bigint:
            expected_packages |= {"cfg-if", "ibig", "static_assertions"}
            assert [node["features"] for node in resolve if names[node["id"]] == "ibig"] == [["std"]]
        assert {names[node["id"]] for node in resolve} == compiled == expected_packages, (name, compiled)
        report = json.loads((evidence / "reachability.json").read_text())
        assert report["dependencies"] == (["ibig"] if bigint else [])
        assert ("bigint" in report["capabilities"]) == bigint
        if name.startswith("float"):
            assert "float-arithmetic" in report["capabilities"]
    check_radix_arguments(fixtures, paths, scratch)
    if paths is not None:
        invalid = scratch / "wrong-type.ex"
        invalid.write_text(
            'defmodule WrongType do\n  def main, do: IO.puts(quotient("five", 2))\n'
            '  defp quotient(a, b), do: div(a, b)\nend\n'
        )
        rejected = run(
            "exn", "check", invalid, "--entry", "WrongType.main/0", "--native",
            "--diagnostics", "json", cwd=scratch, status=1,
        )
        last = json.loads(rejected.stderr.splitlines()[-1])
        assert last["code"] == "EXN-TYPE" and "requires an integer" in last["message"], last
        assert last["span"]["line"] == 3, last


def check_radix_arguments(fixtures, paths, scratch):
    source = fixtures / "radix-invalid.ex"
    for text in ("1_000", "0x10", "+", " 1", "1\n", "１７", "10000000000000000000000000000000000G"):
        oracle = run("elixir", "-r", source, "-e", "RadixInvalidText.main()", "--", text, cwd=scratch, status=1)
        assert oracle.stdout == b"before\n" and b"not a textual representation of an integer" in oracle.stderr
        if paths:
            native = run(paths["radix-invalid"]["executable"], text, cwd=scratch, status=1)
            assert native.stdout == oracle.stdout
            assert b"ArgumentError" in native.stderr and b"not a textual representation of an integer" in native.stderr
    source = fixtures / "radix-big.ex"
    oracle = run("elixir", "-r", source, "-e", "RadixBigConversions.main()", "--", "+aB", cwd=scratch, status=0)
    assert oracle.stdout == lines("AB", HUGE, HUGE), oracle.stdout
    if paths:
        assert run(paths["radix-big"]["executable"], "+aB", cwd=scratch, status=0).stdout == oracle.stdout


if __name__ == "__main__":
    fixtures = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix="exnative-numeric-") as work:
        scratch = Path(work)
        home = scratch / "private-home"
        home.mkdir(mode=0o700)
        os.environ["HOME"] = str(home)
        os.environ["ERL_FLAGS"] = "+S 2:2"
        check(fixtures, paths, scratch)
    print("Pinned Elixir numeric fixtures passed" if paths is None else "M2 numeric differential fixtures passed")
