# Correctly rounded math

Native programs compute the transcendental `:math` functions with correctly
rounded results, from ExNative's own Rust translation of
[CORE-MATH](https://core-math.gitlabpages.inria.fr/) (owner decision,
2026-12-07). This amends [decision 0007](0007-portable-math.md), which chose
the `libm` crate.

Decision 0007 makes results the same bits on every platform by computing
them with one portable library, a Rust port of musl's math library, whose
results can be off by an ulp or two. A correctly rounded function has only
one right result for each input: the exact value rounded to the nearest
binary64. Every correct implementation on every platform returns those
bits, and no implementation can be more accurate.

## Decisions

- **Correctly rounded:** `acos`, `acosh`, `asin`, `asinh`, `atan`, `atan2`,
  `atanh`, `cos`, `cosh`, `erf`, `erfc`, `exp`, `log`, `log10`, `log2`,
  `pow` (and so `**` on floats), `sin`, `sinh`, `tan` and `tanh` return
  CORE-MATH's correctly rounded binary64 results, rounding to nearest with
  ties to even. `ceil`, `floor`, `fmod` and `sqrt` are exact already.
- **Translated, not linked:** ExNative translates the CORE-MATH C for all
  twenty functions into Rust, operation for operation, instead of linking
  the C library. Programs gain no C dependency, and the compiler keeps only
  the functions a program calls, where a linked library would bring its
  code along whole. Rust never fuses a multiplication and an addition on
  its own, so the translation computes what the C specifies. Native
  CORE-MATH runs only in tests, as the oracle the translation must match
  bit for bit on CORE-MATH's worst cases, special values and random inputs.
- **Pinned upstream:** the translation follows one pinned CORE-MATH
  revision, and each translated file names the C file it comes from. To
  take upstream changes, review the upstream diff between the pinned
  revision and a newer one, port the changes, and move the pin; the
  comparison then runs against the new revision's C.
- **License:** CORE-MATH is MIT-licensed. Each translated file keeps the
  copyright and permission notice of the file it translates and says that
  ExNative translated it, and `tests/notices/adapted.txt` lists it.
- **Fused multiply-add:** the translation fuses exactly where CORE-MATH
  does. amd64 programs target x86-64-v3 (Intel Haswell, AMD Excavator and
  later processors), whose FMA instruction makes this fast, and arm64
  always has one. WebAssembly has none and uses the `libm` crate's software
  `fma`, which is slower and returns the same bits. No program calls the
  platform C library's `fma`. Processors older than x86-64-v3 are not
  supported until after release.
- **A deliberate difference from BEAM:** stock OTP calls the host's C math
  library, whose results can differ in the last bit from one system to
  another and from the correctly rounded value. ExNative's results can
  therefore differ from BEAM's in the last bit, and they are the correctly
  rounded ones. The compatibility documentation records the difference,
  and differential tests compare math results with the correctly rounded
  reference, not with BEAM.
- **Until the translation lands**, the `libm` crate of decision 0007 stays
  in use.
- **Where the translation lives:** the port has its own public repository,
  [core_math_rs](https://github.com/pmarreck/core_math_rs) (owner decision
  2026-12-07), and ExNative pins it as the `core-math-rs` flake input. The
  required `coreMathPort` check runs the port's comparison with the C at
  the pinned revision. Moving the pin reruns that comparison. The
  translated files keep their CORE-MATH notices in that repository, whose
  own check verifies them; `tests/notices/adapted.txt` lists only files
  in this one.
