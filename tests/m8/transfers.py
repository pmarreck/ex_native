from pathlib import Path
import re
import resource
import subprocess
import sys
import tempfile


def set_limits():
    stack = 256 * 1024
    address_space = 64 * 1024**2
    resource.setrlimit(resource.RLIMIT_STACK, (stack, stack))
    resource.setrlimit(resource.RLIMIT_AS, (address_space, address_space))


def check(executable, profile, work):
    env = {"TOKIO_WORKER_THREADS": "1", "RUST_MIN_STACK": "262144", "HOME": work}
    baseline = None
    for count in (0, 100_000, 10_000_000):
        result = subprocess.run(
            [executable, str(count)], cwd=work, env=env, capture_output=True,
            timeout=900, preexec_fn=set_limits,
        )
        assert result.returncode == 0, (profile, count, result.stderr)
        assert result.stdout == f"{count * (count + 1) // 2}\ncleanup\n".encode(), result.stdout
        measurement = re.fullmatch(rb"actor allocations (\d+) (\d+) (\d+)\n", result.stderr)
        assert measurement, (profile, count, result.stderr)
        allocations, peak, live = map(int, measurement.groups())
        assert allocations > 0 and peak > 0 and peak >= live, (allocations, peak, live)
        if baseline is None:
            baseline = (peak, live)
        else:
            baseline_peak, baseline_live = baseline
            assert peak <= baseline_peak + 8 * 1024, (profile, count, peak, baseline_peak)
            assert live == baseline_live, (profile, count, live, baseline_live)
        print(
            f"{profile} {count} round trips: {allocations} allocations, "
            f"{peak} bytes peak and {live} remaining",
            flush=True,
        )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="exnative-actor-transfers-") as work:
        check(Path(sys.argv[1]).resolve(), sys.argv[2], work)
