#!/usr/bin/env bash
# Runs scan.sh on the given roots, after proving by controls that it fails on
# each forbidden form and passes on the allowed ones.
# Usage: check.sh SCAN_SCRIPT ROOT...
set -uo pipefail
scan=$1
shift
die() { printf 'portable math check failed: %s\n' "$*" >&2; exit 1; }

control=$(mktemp -d) || exit
trap 'rm -rf -- "$control"' EXIT
cat > "$control/bad.rs" <<'RUST'
fn f(x: f64) -> f64 {
    let a = x.sin();
    let b = x . powf(2.0);
    let c = f64::exp(x);
    let d = x.log::<f64>(2.0);
    let e = libc::cos(x);
    let g = x.mul_add(2.0, 1.0);
    let h = libc::fma(x, 2.0, 1.0);
    a + b + c + d + e + g + h
}
RUST
cat > "$control/good.rs" <<'RUST'
fn f(x: f64) -> f64 {
    // x.sin() in a comment is not a call.
    let a = libm::sin(x).sqrt().floor().abs();
    libm::fma(a, 2.0, 1.0)
}
RUST
out=$(bash "$scan" "$control/bad.rs" 2>&1) && die 'the scan accepted forbidden calls'
for line in 2 3 4 5 6 7 8; do
    grep -qF "bad.rs:$line: " <<<"$out" || die "the scan missed the forbidden call on control line $line"
done
grep -qF 'good.rs' <<<"$out" && die 'the scan flagged an allowed construct'
bash "$scan" "$control/good.rs" || die 'the scan rejected allowed constructs'
bash "$scan" "$@"
