import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile


def run(*command, cwd, env, status=0):
    result = subprocess.run(command, cwd=cwd, env=env, capture_output=True, timeout=120)
    if result.returncode != status:
        raise AssertionError(f"{command}: status {result.returncode}\n{result.stderr.decode(errors='replace')}")
    return result


def check(export, fixture, ffi_source, ffi_fixture, shared_source, shared_libraries, actor_source, scratch):
    local_bin = scratch / "bin"
    local_bin.mkdir()
    compiler = local_bin / "exn"
    with tarfile.open(export / "exn.tar") as archive:
        (member,) = archive.getmembers()
        assert member.name == "exn" and member.isfile(), member
        archive.extract(member, local_bin, filter="data")
    packaged = export / "compiler/bin/exn"
    assert not packaged.is_symlink() and not compiler.is_symlink()
    executable = compiler.read_bytes()
    assert executable.startswith(b"\x7fELF") and executable == packaged.read_bytes()
    env = {
        "PATH": str(local_bin) + os.pathsep + os.environ["PATH"],
        "ERL_FLAGS": "+S 2:2",
        "LANG": "C.UTF-8",
        "TMPDIR": str(scratch),
    }
    for name in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"):
        directory = scratch / name
        directory.mkdir(mode=0o700)
        env[name] = str(directory)
    source = scratch / "hello.ex"
    shutil.copyfile(fixture, source)
    about = run("exn", "--about", cwd=scratch, env=env)
    assert about.stdout.endswith(b"PF=linux-amd64 VARIANT=musl\n"), about.stdout
    args_source = scratch / "arguments.ex"
    args_source.write_text(
        'defmodule Arguments do\n  def main, do: IO.puts(Enum.join(System.argv(), "|"))\nend\n'
    )
    app_arguments = ("--actor", "--target", "actor", "a b", "", "café", "--", "--release")
    before_run = set(scratch.iterdir())
    for argv, expected in (
        (app_arguments, "--actor|--target|actor|a b||café|--|--release\n".encode()),
        ((), b"\n"),
    ):
        oracle = run("elixir", "-r", args_source, "-e", "Arguments.main()", "--", *argv, cwd=scratch, env=env)
        ran = run(
            compiler.with_name("exn"), "run", "arguments.ex", "--entry", "Arguments.main/0",
            "--native", "--release", "--", *argv, cwd=scratch, env=env,
        )
        assert oracle.stdout == expected and ran.stdout == oracle.stdout, (oracle.stdout, ran.stdout)
    assert set(scratch.iterdir()) == before_run, "run left an output in the working directory"
    for profile in ("--release", "--fast"):
        actor = run(
            compiler.with_name("exn"), "run", "arguments.ex", "--entry", "Arguments.main/0",
            "--actor", profile, "--", *app_arguments, cwd=scratch, env=env,
        )
        assert actor.stdout == b"--actor|--target|actor|a b||caf\xc3\xa9|--|--release\n", actor
    oracle = run(
        "elixir", "-r", "hello.ex", "-e", "Hello.main()", cwd=scratch, env=env,
    )
    actor = run(
        compiler.with_name("exn"), "run", "hello.ex", "--entry", "Hello.main/0",
        "--target", "actor", "--release", cwd=scratch, env=env,
    )
    assert actor.stdout == oracle.stdout == b"hello world\n", actor
    report = run(
        compiler, "explain-reachability", "hello.ex", "--entry", "Hello.main/0", "--actor",
        cwd=scratch, env=env,
    )
    graph = json.loads(report.stdout)
    assert graph["dependencies"] == ["tokio"]
    assert graph["capabilities"]["actors"] == ["Hello.main/0", "actors"]
    actors_source = scratch / "actors.ex"
    actors_source.write_text(
        "defmodule Actors do\n  def main, do: Process.monitor(self(), alias: :explicit_unalias)\nend\n"
    )
    actor_operation = run(
        compiler, "check", "actors.ex", "--entry", "Actors.main/0", "--actor",
        "--diagnostics", "json", cwd=scratch, env=env, status=1,
    )
    actor_diagnostic = json.loads(actor_operation.stderr)
    assert actor_diagnostic["code"] == "EXN-ACTOR-UNSUPPORTED", actor_diagnostic
    assert actor_diagnostic["path"][-1] == "actors", actor_diagnostic
    duplicate_target = run(
        compiler.with_name("exn"), "check", "hello.ex", "--entry", "Hello.main/0", "--native",
        "--actor", "--diagnostics", "json", cwd=scratch, env=env, status=2,
    )
    assert json.loads(duplicate_target.stderr)["code"] == "EXN-INVOCATION", duplicate_target.stderr
    numeric_source = scratch / "arithmetic.ex"
    numeric_source.write_text(
        'defmodule Arithmetic do\n  def main, do: IO.puts(add(9223372036854775807, 1))\n'
        '  defp add(a, b), do: a + b\nend\n'
    )
    promoted = run(
        compiler.with_name("exn"), "run", "arithmetic.ex", "--entry", "Arithmetic.main/0",
        "--native", "--release", cwd=scratch, env=env,
    )
    assert promoted.stdout == b"9223372036854775808\n", promoted.stdout
    run(
        compiler, "build", "arithmetic.ex", "--entry", "Arithmetic.main/0",
        "--native", "--fast", "--out", "fast", cwd=scratch, env=env,
    )
    accelerated = (scratch / "fast").resolve(strict=True)
    assert run("nix-store", "-q", "--references", accelerated, cwd=scratch, env=env).stdout == b""
    isolated = run(
        "bwrap", "--unshare-all", "--die-with-parent", "--ro-bind", accelerated, "/fast",
        "--clearenv", "--setenv", "PATH", "/unavailable", "/fast",
        cwd=scratch, env=env,
    )
    assert isolated.stdout == promoted.stdout and isolated.stderr == b"", isolated
    map_source = scratch / "map.ex"
    map_source.write_text(
        'defmodule MapBuild do\n'
        '  def main do\n'
        '    [argument] = System.argv()\n'
        '    value = String.to_integer(argument)\n'
        '    map = Map.put(%{key: 1}, :key, value)\n'
        '    IO.puts(Map.get(map, :key, 0))\n'
        '  end\n'
        'end\n'
    )
    run(
        compiler, "build", "map.ex", "--entry", "MapBuild.main/0",
        "--native", "--small", "--out", "small map", cwd=scratch, env=env,
    )
    small_map = (scratch / "small map").resolve(strict=True)
    assert run("nix-store", "-q", "--references", small_map, cwd=scratch, env=env).stdout == b""
    result = run(small_map, "9223372036854775808", cwd=scratch, env=env)
    assert result.stdout == b"9223372036854775808\n" and result.stderr == b"", result
    join_source = scratch / "join.ex"
    join_source.write_text(
        'defmodule JoinBuild do\n'
        '  def main do\n'
        '    IO.puts(Enum.map(System.argv(), &String.duplicate(&1, 2)) |> Enum.join())\n'
        '  end\n'
        'end\n'
    )
    run(
        compiler, "build", "join.ex", "--entry", "JoinBuild.main/0",
        "--native", "--small", "--out", "small join", cwd=scratch, env=env,
    )
    small_join = (scratch / "small join").resolve(strict=True)
    assert run("nix-store", "-q", "--references", small_join, cwd=scratch, env=env).stdout == b""
    for arguments, expected in [((), b"\n"), (("é", "🍊"), "éé🍊🍊\n".encode())]:
        result = run(small_join, *arguments, cwd=scratch, env=env)
        assert result.stdout == expected and result.stderr == b"", result
    error_source = scratch / "arithmetic-error.ex"
    error_source.write_text(
        'defmodule ArithmeticErrorCase do\n  def main, do: IO.puts(quotient(1, 0))\n'
        '  defp quotient(a, b), do: div(a, b)\nend\n'
    )
    for profile in ("--release", "--small", "--fast"):
        failed = run(
            compiler.with_name("exn"), "run", "arithmetic-error.ex", "--entry", "ArithmeticErrorCase.main/0",
            "--native", profile, cwd=scratch, env=env, status=1,
        )
        assert not failed.stdout and b"(ArithmeticError)" in failed.stderr, failed.stderr
    failed = run(
        compiler, "run", "arithmetic-error.ex", "--entry", "ArithmeticErrorCase.main/0",
        "--actor", "--release", cwd=scratch, env=env, status=1,
    )
    assert not failed.stdout and b"(ArithmeticError)" in failed.stderr, failed.stderr
    arguments = ("build", "hello.ex", "--entry", "Hello.main/0", "--target", "native")
    release = run(compiler, *arguments, "--release", "--out", "hello release", cwd=scratch, env=env)
    assert not release.stdout, release.stdout
    run(compiler, *arguments, "--small", "--out", "hello small", cwd=scratch, env=env)
    run(compiler, *arguments, "--debug", cwd=scratch, env=env)
    assert (scratch / "hello small").stat().st_size * 2 < (scratch / "hello release").stat().st_size
    for name in ("hello release", "hello small", "hello"):
        output = scratch / name
        assert output.is_symlink(), output
        executable = output.resolve(strict=True)
        assert run("nix-store", "-q", "--references", executable, cwd=scratch, env=env).stdout == b""
        sections = run("readelf", "-SW", executable, cwd=scratch, env=env).stdout
        assert (b".debug_info" in sections) == (name == "hello"), sections
        # Bind only the executable. The application root contains no Nix
        # store, interpreter, shared library, Elixir, or helper process.
        isolated = run(
            "bwrap", "--unshare-all", "--die-with-parent", "--ro-bind", executable, "/hello",
            "--clearenv", "--setenv", "PATH", "/unavailable", "/hello",
            cwd=scratch, env=env,
        )
        assert isolated.stdout == b"hello world\n" and isolated.stderr == b"", isolated
    negative = run(
        "bwrap", "--unshare-all", "--die-with-parent",
        "--ro-bind", shutil.which("python3"), "/python", "/python",
        cwd=scratch, env=env, status=1,
    )
    assert b"execvp" in negative.stderr and b"No such file or directory" in negative.stderr, negative.stderr

    run(
        compiler, "build", actor_source, "--entry", "ExNativeActorLifecycle.main/0",
        "--actor", "--release", "--out", "actor release", cwd=scratch, env=env,
    )
    actor_executable = (scratch / "actor release").resolve(strict=True)
    assert run("nix-store", "-q", "--references", actor_executable, cwd=scratch, env=env).stdout == b""
    beam_actor = run("elixir", "-r", actor_source, "-e", "ExNativeActorLifecycle.main()", cwd=scratch, env=env)
    isolated = run(
        "bwrap", "--unshare-all", "--die-with-parent", "--ro-bind", actor_executable, "/actor",
        "--clearenv", "--setenv", "PATH", "/unavailable", "/actor",
        cwd=scratch, env=env,
    )
    assert isolated.stdout == beam_actor.stdout == b"worker ready\nhellohello\nworker stopped\n"
    assert isolated.stderr == beam_actor.stderr == b""

    sentinel = scratch / "existing"
    sentinel.write_bytes(b"retain me")
    rejected = run(
        compiler, *arguments, "--out", "existing", "--diagnostics", "json", cwd=scratch, env=env, status=1,
    )
    message = json.loads(rejected.stderr)
    assert message["code"] == "EXN-BUILD" and "already exists" in message["message"], message
    assert sentinel.read_bytes() == b"retain me"

    archive = scratch / "foreign library.a"
    archive.symlink_to(ffi_fixture / "libexnative-fixture.a")
    base_arguments = (ffi_source, "--entry", "NativeCScalars.main/0", "--native")
    expected = run(ffi_fixture / "oracle", cwd=scratch, env=env).stdout
    for profile, name in (("--release", "foreign"), ("--fast", "fast foreign")):
        run(compiler, "build", *base_arguments, profile, "--link-static", archive, "--out", name, cwd=scratch, env=env)
        assert run(scratch / name, cwd=scratch, env=env).stdout == expected
    arguments = (*base_arguments, "--release", "--link-static")
    invalid = scratch / "invalid.a"
    invalid.write_bytes(b"invalid library data")
    rejected = run(compiler, "build", *arguments, invalid, "--out", "failed-foreign", cwd=scratch, env=env, status=1)
    assert b"expected a static archive" in rejected.stderr
    assert not (scratch / "failed-foreign").exists()

    shared_arguments = (shared_source, "--entry", "NativeSharedLibrary.main/0", "--native", "--dynamic")
    native = run(
        compiler, "run", *shared_arguments, "--debug", "--",
        shared_libraries / "library one.so", shared_libraries / "library two.so",
        cwd=scratch, env=env,
    )
    assert native.stdout == b"library\nvalue\n31\n32\n211\n33\n2.5\n24\n54\n", native
    rejected = run(compiler, "build", *shared_arguments, "--small", cwd=scratch, env=env, status=2)
    assert b"--dynamic requires the release or debug profile" in rejected.stderr, rejected


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="exnative-build-check-") as work:
        check(*(Path(value) for value in sys.argv[1:]), Path(work))
    print("ExNative public build and empty-root deployment passed")
