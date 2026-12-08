# Portable floating-point math

Native programs compute transcendental functions (`:math.sin/1`,
`:math.exp/1`, `:math.pow/2`, and the rest, including `**` on floats) with
the `libm` crate, a pure Rust port of musl's math library. They never call
the platform C library or Rust's standard float methods for these
functions, because those reach the host's libm and its last-bit rounding
differs between glibc, musl, and other platforms.

[Decision 0014](0014-correctly-rounded-math.md) amends this: the
transcendental functions are being translated into Rust from CORE-MATH to
return correctly rounded results, and amd64 programs target x86-64-v3. The
`libm` crate stays in use until the translation lands.

Stock OTP calls the platform math library, so the same Elixir program can
print different floats on different systems. ExNative deliberately does
not reproduce that dependence: a native program's results are the same
bits on every supported platform. The math qualification compares result
bits across Linux amd64 with musl and glibc, emulated Linux arm64, and
WASI, and checks accuracy against a pinned MPFR oracle (within two ULPs of
the reference, with sign and error category preserved).

Consequences:

- A native result can differ in its last bits from BEAM on a particular
  host, where BEAM inherits that host's libm. Differential tests compare
  math results with the MPFR oracle and across ExNative's own platforms,
  not bit for bit with BEAM.
- New float operations use `libm` or an exactly rounded algorithm of their
  own, such as IEEE square root, never `std` methods like `f64::sin` or
  `f64::powf`.
