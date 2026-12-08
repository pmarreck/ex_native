#!/usr/bin/env bash
# Enforces docs/decisions/0007-portable-math.md: Rust source that the compiler,
# its runtime or a generated program contains must not call a float function
# that reaches the host's math library. Usage: scan.sh ROOT...
# Prints "file:line: text" for each forbidden call and exits 1 if there are any.
#
# Forbidden: every f64 method in Rust's standard library documentation
# (https://doc.rust-lang.org/std/primitive.f64.html, listing of 2026-12) that
# is not correctly rounded, so that its result can differ between platforms:
# the powers, roots other than sqrt, exponentials, logarithms, trigonometric
# and hyperbolic functions, hypot, gamma and error functions. powi is included
# because it lowers to a compiler-rt call that is not correctly rounded.
# mul_add, and the C library's fma through libc, are forbidden too: a fused
# multiply-add is exactly rounded, but where the target has no FMA
# instruction (baseline x86_64, WebAssembly) mul_add calls the platform C
# library's fma, which the decision rules out; libm::fma is the portable one.
#
# Allowed because IEEE 754 defines them exactly rounded or exact, so every
# platform returns the same bits: sqrt, floor, ceil, round, round_ties_even,
# trunc, fract, abs, signum, copysign, min, max, clamp, recip, rem_euclid,
# div_euclid, to_degrees, to_radians (one multiplication or division by a
# constant). Calls to the libm crate are the sanctioned path and are not
# matched.
set -uo pipefail

names='sin|cos|tan|asin|acos|atan|atan2|sin_cos|sinh|cosh|tanh|asinh|acosh|atanh|exp|exp2|exp_m1|ln|ln_1p|log|log2|log10|powf|powi|cbrt|hypot|gamma|ln_gamma|erf|erfc|mul_add|fma'
# A method call (with an optional turbofish), or the path form f64::sin(...),
# or the C library's function through the libc crate.
pattern="(\\.[[:space:]]*($names)[[:space:]]*(::<[^>]*>)?[[:space:]]*\\()|(\\b(f64|f32|libc)::($names)f?[[:space:]]*[(,)])"

(($# > 0)) || { echo 'usage: scan.sh ROOT...' >&2; exit 2; }
status=0
for root in "$@"; do
    [[ -e $root ]] || { echo "portable math: no such path: $root" >&2; exit 2; }
done
found=$(grep -rnHE --include='*.rs' -e "$pattern" -- "$@" | grep -Ev '^[^:]*:[0-9]+:[[:space:]]*//') || true
if [[ -n $found ]]; then
    printf 'portable math: forbidden platform float call (use the libm crate; docs/decisions/0007-portable-math.md):\n' >&2
    printf '%s\n' "$found" | sed 's/^\([^:]*:[0-9]*\):/\1: /' >&2
    status=1
fi
exit "$status"
