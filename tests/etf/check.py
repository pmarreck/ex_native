import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def frame(data):
    return len(data).to_bytes(4, "big") + data


def run(command, work, env, data=None):
    return subprocess.run(command, cwd=work, env=env, input=data, capture_output=True, timeout=30)


def check(executable, evidence, peer, work):
    env = {
        "PATH": os.environ["PATH"], "HOME": work, "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2",
    }
    result = run(["elixir", peer, executable], work, env)
    assert result.returncode == 0, result.stderr
    assert b"Framed ETF worker, supervisor restart, and opaque fields passed" in result.stdout.splitlines(), result.stdout
    graph = json.loads((evidence / "reachability.json").read_text())
    assert "etf-worker" in graph["capabilities"] and "tokio" not in graph["dependencies"], graph

    request = b"\x83\x68\x03\x77\x07request"
    reply = b"\x83\x68\x03\x77\x05reply"
    # A tuple containing a NUL-delimited binary and a legacy Latin-1 atom.
    opaque = b"\x68\x02\x6d\x00\x00\x00\x03A\x00B\x64\x00\x01\xe9"
    result = run([executable], work, env, frame(request + b"\x61\x00" + opaque) * 2)
    assert result.returncode == 0, result.stderr
    assert result.stdout == frame(reply + b"\x61\x01" + opaque) * 2, result.stdout

    for data, expected in [
        (b"\x00\x00\x00\x00", b"frame length is outside"),
        ((16 * 1024**2 + 1).to_bytes(4, "big"), b"frame length is outside"),
        (b"\x00\x00\x00", b"failed to fill whole buffer"),
        (frame(request + b"\x61\x00\x68\x01"), b"truncated elements"),
        (frame(request + b"\x61\x00\x6a\x6a"), b"trailing bytes"),
        (frame(request + b"\x61\x00\x50"), b"unsupported term tag"),
        (frame(request + b"\x6e\x08\x00\xff\xff\xff\xff\xff\xff\xff\x7f\x6a"), b"result outside i64"),
    ]:
        result = run([executable], work, env, data)
        assert result.returncode == 1 and result.stdout == b"", result
        assert expected in result.stderr, (expected, result.stderr)

    noisy = Path(work) / "noisy-worker.ex"
    noisy.write_text(
        "defmodule NoisyWorker do\n"
        "  @compile {:no_warn_undefined, ExNative.ETF}\n"
        "  def main, do: ExNative.ETF.serve_int64(&advance/1)\n"
        "  defp advance(value) do\n"
        '    IO.puts("would corrupt the reply")\n'
        "    value + 1\n"
        "  end\n"
        "end\n"
    )
    result = run(
        ["exn", "check", noisy, "--native", "--entry", "NoisyWorker.main/0", "--diagnostics", "json"],
        work, env,
    )
    assert result.returncode == 1, result
    diagnostic = json.loads(result.stderr)
    assert diagnostic["code"] == "EXN-ETF" and diagnostic["span"]["line"] == 5, diagnostic


if __name__ == "__main__":
    executable, evidence, peer = (Path(value).resolve() for value in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix="exnative-etf-") as work:
        check(executable, evidence, peer, work)
    print("Framed ETF requests, exact opaque bytes, and BEAM supervision passed")
