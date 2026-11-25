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


def check(applications, peer, work):
    bounded = applications["bounded"]
    executable = bounded["executable"]
    binary_worker = applications["binary"]["executable"]
    integer_worker = applications["integer"]["executable"]
    atom_worker = applications["atom"]["executable"]
    term_worker = applications["term"]["executable"]
    env = {
        "PATH": os.environ["PATH"], "HOME": work, "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2",
    }
    result = run(["elixir", peer, executable, binary_worker, integer_worker, atom_worker, term_worker], work, env)
    assert result.returncode == 0, result.stderr
    assert b"Framed ETF worker, supervisor restart, and opaque fields passed" in result.stdout.splitlines(), result.stdout
    assert b"Framed ETF binary payloads and opaque fields passed" in result.stdout.splitlines(), result.stdout
    assert b"Framed ETF arbitrary-precision integers and opaque fields passed" in result.stdout.splitlines(), result.stdout
    assert b"Framed ETF atoms and opaque fields passed" in result.stdout.splitlines(), result.stdout
    assert b"Framed ETF tuples, lists, and maps passed" in result.stdout.splitlines(), result.stdout
    graph = json.loads((Path(bounded["evidence"]) / "reachability.json").read_text())
    assert "etf-worker" in graph["capabilities"] and "tokio" not in graph["dependencies"], graph
    binary_graph = json.loads((Path(applications["binary"]["evidence"]) / "reachability.json").read_text())
    assert "ExNative.ETF.serve_binary/1" in binary_graph["adapters"], binary_graph
    assert "etf-worker" in binary_graph["capabilities"] and "tokio" not in binary_graph["dependencies"], binary_graph
    integer_graph = json.loads((Path(applications["integer"]["evidence"]) / "reachability.json").read_text())
    assert "ExNative.ETF.serve_integer/1" in integer_graph["adapters"], integer_graph
    assert integer_graph["dependencies"] == ["ibig"], integer_graph
    atom_graph = json.loads((Path(applications["atom"]["evidence"]) / "reachability.json").read_text())
    assert "ExNative.ETF.serve_atom/2" in atom_graph["adapters"] and atom_graph["dependencies"] == [], atom_graph
    term_graph = json.loads((Path(applications["term"]["evidence"]) / "reachability.json").read_text())
    assert "ExNative.ETF.serve_term/2" in term_graph["adapters"]
    assert term_graph["dependencies"] == ["ibig"], term_graph

    request = b"\x83\x68\x03\x77\x07request"
    reply = b"\x83\x68\x03\x77\x05reply"
    # A tuple containing a NUL-delimited binary and a legacy Latin-1 atom.
    opaque = b"\x68\x02\x6d\x00\x00\x00\x03A\x00B\x64\x00\x01\xe9"
    result = run([executable], work, env, frame(request + b"\x61\x00" + opaque) * 2)
    assert result.returncode == 0, result.stderr
    assert result.stdout == frame(reply + b"\x61\x01" + opaque) * 2, result.stdout

    empty = b"\x6d\x00\x00\x00\x00"
    byte_aligned_bits = b"\x4d\x00\x00\x00\x03\x08\x00\xffA"
    input_frames = frame(request + empty + opaque) + frame(request + byte_aligned_bits + opaque)
    output_frames = (
        frame(reply + b"\x6d\x00\x00\x00\x02\x00\xff" + opaque)
        + frame(reply + b"\x6d\x00\x00\x00\x05\x00\xffA\x00\xff" + opaque)
    )
    result = run([binary_worker], work, env, input_frames)
    assert result.returncode == 0 and result.stdout == output_frames, result
    for payload, error in [
        (b"\x61\x00\x6a", b"expected binary"),
        (b"\x4d\x00\x00\x00\x01\x03\xe0\x6a", b"expected byte-aligned binary"),
        (b"\x6d\x00\x00\x00\x05\x20\x6a", b"truncated term"),
    ]:
        result = run([binary_worker], work, env, frame(request + payload))
        assert result.returncode == 1 and result.stdout == b"" and error in result.stderr, result

    small_big_maximum = b"\x6e\xff\x00" + b"\xff" * 255
    large_big_minimum = b"\x6f\x00\x00\x01\x00\x00" + b"\x00" * 255 + b"\x01"
    negative_large = b"\x6f\x00\x00\x01\x00\x01" + b"\x00" * 255 + b"\x01"
    negative_small = b"\x6e\xff\x01" + b"\xff" * 255
    result = run(
        [integer_worker], work, env,
        frame(request + small_big_maximum + opaque) + frame(request + negative_large + opaque),
    )
    assert result.returncode == 0 and result.stdout == (
        frame(reply + large_big_minimum + opaque) + frame(reply + negative_small + opaque)
    ), result
    result = run([integer_worker], work, env, frame(request + b"\x6e\x01\x02\x01\x6a"))
    assert result.returncode == 1 and result.stdout == b"" and b"invalid bignum sign" in result.stderr, result

    latin1 = b"\x64\x00\x01\xe9"
    utf8 = b"\x77\x02\xc3\xa9"
    expected_atom = frame(reply + b"\x77\x04done" + opaque)
    atom_encodings = (latin1, utf8, b"\x73\x01\xe9", b"\x76\x00\x02\xc3\xa9")
    result = run([atom_worker], work, env, b"".join(frame(request + atom + opaque) for atom in atom_encodings))
    assert result.returncode == 0 and result.stdout == expected_atom * len(atom_encodings), result
    for atom, reason in [
        (b"\x77\x06absent", b"atom is not declared for this worker"),
        (b"\x77\x01\xff", b"invalid UTF-8 atom"),
    ]:
        result = run([atom_worker], work, env, frame(request + atom + opaque))
        assert result.returncode == 1 and result.stdout == b"" and reason in result.stderr, result

    term = request + b"\x68\x03\x77\x09transform"
    binary_key = b"\x6d\x00\x00\x00\x01k"
    map_entry = binary_key + b"\x6c\x00\x00\x00\x01\x61\x09\x6b\x00\x02\x01\x02"
    single_map = b"\x74\x00\x00\x00\x01"
    expected_entry = binary_key + b"\x6c\x00\x00\x00\x03\x61\x0a\x61\x02\x61\x03\x6a"
    expected_term = reply + b"\x68\x04\x77\x06result" + single_map + expected_entry
    expected_term += empty + b"\x68\x02\x61\x01\x6a" + opaque
    result = run([term_worker], work, env, frame(term + single_map + map_entry + empty + opaque))
    assert result.returncode == 0 and result.stdout == frame(expected_term), result
    for payload, reason in [
        (request + b"\x68\x00", b"tuple arity does not match the schema"),
        (term + b"\x74\xff\xff\xff\xff", b"truncated map entries"),
        (term + b"\x74\x00\x00\x00\x02" + map_entry * 2 + empty + opaque, b"duplicate map key"),
        (term + single_map + binary_key + b"\x6c\x00\x00\x00\x01\x61\x09\x61\x04" + empty + opaque,
         b"expected a proper list"),
    ]:
        result = run([term_worker], work, env, frame(payload))
        assert result.returncode == 1 and result.stdout == b"" and reason in result.stderr, result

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
    applications = json.loads(Path(sys.argv[1]).read_text())
    peer = Path(sys.argv[2]).resolve()
    with tempfile.TemporaryDirectory(prefix="exnative-etf-") as work:
        check(applications, peer, work)
    print("Framed ETF scalar and structured payloads and BEAM supervision passed")
