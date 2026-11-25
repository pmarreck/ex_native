import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

from release import check_matrix, incomplete


ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/m0"
TARGET = "x86_64-unknown-linux-musl"
LINK_FLAGS = ("-Clinker=rust-lld", "-Clinker-flavor=ld.lld", "-Clink-self-contained=yes")
PROFILE = """
[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = "symbols"
"""
REJECTED_DEPENDENCIES = {"ibig", "tokio"}


def require(condition, detail):
    if not condition:
        raise RuntimeError(detail)


def run(*command, cwd, env, succeeds=True):
    result = subprocess.run(
        command, cwd=cwd, env=env, capture_output=True, timeout=120, check=False
    )
    if (result.returncode == 0) != succeeds:
        output = (result.stdout + result.stderr).decode(errors="replace")
        raise RuntimeError(f"{command[0]} exited {result.returncode}\n{output[-12000:]}")
    return result.stdout if succeeds else result.stderr


def check_release_guard(scratch):
    rows = check_matrix(ROOT)
    # Exercise the incomplete and complete cases using the same set of required IDs.
    incomplete_rows = rows | {"R12": "implemented"}
    require("R12" in incomplete(incomplete_rows), "release guard accepted unverified R12")
    require(not incomplete(dict.fromkeys(rows, "verified")), "guard rejects a complete matrix")

    fixture = scratch / "release-guard"
    documentation = fixture / "docs"
    documentation.mkdir(parents=True)
    (documentation / "ExNative-SPEC.md").write_bytes((ROOT / "docs/ExNative-SPEC.md").read_bytes())
    matrix = (ROOT / "docs/compatibility.md").read_text()
    path = documentation / "compatibility.md"
    target = next(line for line in matrix.splitlines() if line.startswith("| R12 |"))
    for invalid in (
        matrix.replace(target, ""),
        matrix.replace(target, target + "\n" + target),
        matrix.replace(target, target.replace(f"| {rows['R12']} |", f"|\n{rows['R12']} |")),
    ):
        path.write_text(invalid)
        try:
            check_matrix(fixture)
        except ValueError as error:
            require("one valid status" in str(error), str(error))
        else:
            raise RuntimeError("release guard accepted a malformed matrix")


def check_frontend(scratch, env):
    output = run(
        "elixir", "-r", ROOT / "frontend/capture.exs", FIXTURES / "frontend-test.exs",
        cwd=scratch, env=env,
    ).decode()
    result = re.search(r"^Result: (\d+) passed$", output, re.MULTILINE)
    require(result is not None and int(result[1]) >= 2, output)
    return {"passed": int(result[1])}


def check_tail(scratch, env):
    report = {}
    rustc = ("rustc", "--edition=2024", "--target", TARGET, *LINK_FLAGS)
    rejected = run(
        *rustc, FIXTURES / "tail-incompatible.rs", "--emit=metadata", "-o", scratch / "bad.rmeta",
        cwd=scratch, env=env, succeeds=False,
    ).decode()
    require("become" in rejected and "signature" in rejected, rejected)
    report["incompatible_signature"] = rejected.replace(str(FIXTURES), "tests/m0")

    for profile, optimization in (("debug", "0"), ("release", "3")):
        binary = scratch / f"tail-{profile}"
        ir = binary.with_suffix(".ll")
        run(
            *rustc, FIXTURES / "tail.rs", "-C", f"opt-level={optimization}",
            "-C", "panic=unwind", f"--emit=link={binary},llvm-ir={ir}",
            cwd=scratch, env=env,
        )
        ir_text = ir.read_text()
        for name in ("odd", "even"):
            require(
                re.search(rf"musttail call[^\n]*@[^\n]*tail[0-9]+{name}", ir_text) is not None,
                f"{profile}: no LLVM musttail call to {name}",
            )
        measurements = {}
        transfers = 10_000_001
        expected = (transfers // 2) * 4 + transfers % 2
        for mode in ("become", "dispatcher"):
            checksum, span = map(int, run(binary, mode, str(transfers), cwd=scratch, env=env).split())
            require(checksum == expected, f"{profile}/{mode}: checksum {checksum}")
            require(span <= 2048, f"{profile}/{mode}: sampled stack span {span}")
            measurements[mode] = {"transfers": transfers, "checksum": checksum, "stack_span": span}
        samples = [
            tuple(map(int, run(binary, "ordinary", str(n), cwd=scratch, env=env).split()))
            for n in (16, 64)
        ]
        require([sample[0] for sample in samples] == [136, 2080], f"ordinary: {samples}")
        require(samples[1][1] > 2 * samples[0][1] > 0, f"stack control: {samples}")
        measurements["ordinary_stack_spans"] = [sample[1] for sample in samples]
        report[profile] = measurements
    return report


def package(directory, name, source):
    (directory / "src").mkdir(parents=True)
    (directory / "src/main.rs").write_text(source)
    (directory / "Cargo.toml").write_text(
        f'[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n'
        + PROFILE
    )
    (directory / "Cargo.lock").write_text(
        f'version = 4\n\n[[package]]\nname = "{name}"\nversion = "0.0.0"\n'
    )


def generate_stdout_package(directory, message):
    data = ", ".join(map(str, message))
    source = (
        "use std::io::{self, Write};\n\n"
        "fn main() -> io::Result<()> {\n"
        f"    io::stdout().lock().write_all(&[{data}])\n"
        "}\n"
    )
    package(directory, "generated-hello", source)


def observe_build(directory, env):
    cargo_env = env | {
        "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(
            [*LINK_FLAGS, f"--remap-path-prefix={directory}=/exnative"]
        ),
    }
    build = run(
        "cargo", "build", "--frozen", "--release", "--target", TARGET,
        "--message-format=json", cwd=directory, env=cargo_env,
    )
    metadata = run(
        "cargo", "metadata", "--frozen", "--format-version=1", "--filter-platform", TARGET,
        cwd=directory, env=cargo_env,
    )
    graph = json.loads(metadata)
    names = {item["id"]: item["name"] for item in graph["packages"]}
    active = {
        names[node["id"]]: node["features"] for node in graph["resolve"]["nodes"]
    }
    events = [json.loads(line) for line in build.splitlines()]
    compiled = sorted({
        names[event["package_id"]]
        for event in events if event["reason"] == "compiler-artifact" and not event["fresh"]
    })
    scratch_prefix = os.fsencode(directory.parent)
    (directory / "cargo-metadata.json").write_bytes(metadata.replace(scratch_prefix, b"/probe"))
    (directory / "cargo-build.jsonl").write_bytes(build.replace(scratch_prefix, b"/probe"))
    return {"active_features": active, "compiled_packages": compiled}


def inspect_binary(binary, scratch, env):
    headers = run("readelf", "-hlWd", binary, cwd=scratch, env=env).decode()
    require("Advanced Micro Devices X86-64" in headers, f"unexpected architecture: {binary}")
    require(not re.search(r"\b(?:INTERP|NEEDED|RPATH|RUNPATH)\b", headers), headers)
    require(b"/nix/store/" not in binary.read_bytes(), f"embedded Nix path in {binary.name}")
    sections = run("readelf", "-SW", binary, cwd=scratch, env=env).decode()
    sizes = {
        name: int(size, 16)
        for name, size in re.findall(
            r"\[\s*\d+\]\s+(\S+)\s+\S+\s+\w+\s+\w+\s+(\w+)", sections
        )
        if name in {".text", ".rodata", ".data", ".bss"}
    }
    require(".text" in sizes, sections)
    return {"file_bytes": binary.stat().st_size, "section_bytes": sizes}


def check_packages(scratch, env, artifact_dir, vendor):
    deployment_env = {"PATH": "/nonexistent", "LC_ALL": "C"}
    oracle = run("elixir", "-r", FIXTURES / "hello.ex", "-e", "Hello.main()", cwd=scratch, env=env)
    require(oracle == b"hello world\n", f"unexpected Elixir oracle output: {oracle!r}")

    generated = scratch / "generated"
    generate_stdout_package(generated, b"hello world\n")
    handwritten = scratch / "handwritten"
    package(handwritten, "handwritten-hello", (FIXTURES / "handwritten-hello.rs").read_text())

    control = scratch / "dependencies"
    (control / "src").mkdir(parents=True)
    shutil.copyfile(FIXTURES / "dependency-control/src/main.rs", control / "src/main.rs")
    shutil.copyfile(FIXTURES / "dependency-control/Cargo.lock", control / "Cargo.lock")
    manifest = (FIXTURES / "dependency-control/Cargo.toml").read_text()
    (control / "Cargo.toml").write_text(manifest + PROFILE)
    (control / ".cargo").mkdir()
    (control / ".cargo/config.toml").write_text(
        '[source.crates-io]\nreplace-with = "vendored"\n[source.vendored]\n'
        f'directory = {json.dumps(vendor)}\n'
    )
    control_report = observe_build(control, env)
    require(REJECTED_DEPENDENCIES <= set(control_report["active_features"]), "invalid graph control")
    require(REJECTED_DEPENDENCIES <= set(control_report["compiled_packages"]), "invalid trace control")
    require(control_report["active_features"]["ibig"] == ["std"], "unexpected ibig features")
    require(control_report["active_features"]["tokio"] == ["rt"], "unexpected Tokio features")
    control_binary = control / "target" / TARGET / "release/exnative-m0-dependency-control"
    value = run(control_binary, cwd=scratch, env=deployment_env)
    require(value == f"{1 << 130}\n".encode(), "bigint/Tokio control output differs")

    report = {"dependency_control": control_report}
    for directory, name in [(generated, "generated-hello"), (handwritten, "handwritten-hello")]:
        manifest = tomllib.loads((directory / "Cargo.toml").read_text())
        require(not manifest.get("dependencies"), f"{name} declared dependencies")
        build = observe_build(directory, env)
        require(build == {"active_features": {name: []}, "compiled_packages": [name]}, build)
        binary = directory / "target" / TARGET / "release" / name
        require(run(binary, cwd=scratch, env=deployment_env) == oracle, f"{name} oracle bytes differ")
        report[name] = build | inspect_binary(binary, scratch, env)
        shutil.copy2(binary, artifact_dir / "bin" / name)
        evidence = artifact_dir / "share/exnative-m0" / name
        evidence.mkdir()
        for filename in ("Cargo.toml", "Cargo.lock", "cargo-metadata.json", "cargo-build.jsonl"):
            shutil.copyfile(directory / filename, evidence / filename)
        shutil.copyfile(directory / "src/main.rs", evidence / "main.rs")

    baseline = report["handwritten-hello"]["file_bytes"]
    budget = max(32 * 1024, baseline // 4)
    overhead = report["generated-hello"]["file_bytes"] - baseline
    require(overhead <= budget, f"hello overhead {overhead} exceeds {budget}")
    return report | {"budget_bytes": budget, "overhead_bytes": overhead}


def main(out, vendor):
    (out / "bin").mkdir(parents=True)
    evidence = out / "share/exnative-m0"
    evidence.mkdir(parents=True)
    with tempfile.TemporaryDirectory(prefix="exnative-m0-") as work:
        scratch = Path(work)
        check_release_guard(scratch)
        private = scratch / "private"
        private.mkdir(mode=0o700)
        env = {
            "PATH": os.environ["PATH"],
            "LC_ALL": "C.UTF-8",
            "ERL_FLAGS": "+S 2:2",
            "HOME": str(private),
            "CARGO_HOME": str(private / "cargo"),
            "TMPDIR": str(scratch),
        }
        for name in ("CONFIG", "DATA", "STATE", "CACHE", "RUNTIME"):
            directory = private / name.lower()
            directory.mkdir(mode=0o700)
            env[f"XDG_{name}_HOME" if name != "RUNTIME" else "XDG_RUNTIME_DIR"] = str(directory)
        run(
            "rustfmt", "--check", "--edition", "2024", *sorted(FIXTURES.rglob("*.rs")),
            cwd=scratch, env=env,
        )
        versions = {
            tool: run(tool, *flags, cwd=scratch, env=env).decode().strip()
            for tool, flags in (("rustc", ("-vV",)), ("cargo", ("-V",)), ("elixir", ("--version",)))
        }
        require("5f4effd579500175af844241eb179e756190f1e7" in versions["rustc"], versions)
        require("Elixir 1.20.5" in versions["elixir"], versions)
        otp_version, regex_version, unicode_version = run(
            "elixir", "-e",
            'IO.puts(String.trim(File.read!(Path.join([to_string(:code.root_dir()), "releases", "28", "OTP_VERSION"])))); '
            'IO.puts(:re.version()); '
            'IO.puts(Enum.join(Tuple.to_list(String.Unicode.version()), ".")); '
            'unless Regex.named_captures(~r/(?<=#)(?<id>\\d+)/, "#42") == %{"id" => "42"}, do: exit(:regex_probe_failed)',
            cwd=scratch, env=env,
        ).decode().splitlines()
        require(otp_version == "28.5.0.8", otp_version)
        require(regex_version == "10.47 2025-10-21", regex_version)
        require(unicode_version == "17.0.0", unicode_version)
        lifecycle = run(
            "elixir", ROOT / "examples/root-lifecycle.exs", cwd=scratch, env=env,
        ).decode().splitlines()
        require(lifecycle == ["supervised worker ready", "root supervisor stopped"], lifecycle)
        report = {
            "platform": "linux-amd64",
            "target": TARGET,
            "link_flags": LINK_FLAGS,
            "versions": versions,
            "otp_version": otp_version,
            "oracle_regex_version": regex_version,
            "oracle_unicode_version": unicode_version,
            "oracle_root_lifecycle": lifecycle,
            "frontend": check_frontend(scratch, env),
            "tail": check_tail(scratch, env),
            "packages": check_packages(scratch, env, out, vendor),
        }
    (evidence / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    print("ExNative M0 probes passed")


if __name__ == "__main__":
    main(Path(sys.argv[1]), sys.argv[2])
