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
- **How programs get the port:** the compiler copies core_math_rs's
  manifest, LICENSE, NOTICE and sources at the pinned revision into the
  generated project of each program that calls a transcendental function,
  as a path dependency built at opt-level 3, even in programs built for
  size: at opt-level `s` it ran 4 to 26 percent behind the C. The
  generated project stays complete on its own. The compiler does not
  carry the sources: the build environment names their directory
  (`EXN_CORE_MATH_SOURCE`, an SDK's layout, or the path the packaged
  compiler was built with), and the compiler checks it before copying it:
  its version, its notices, an export for every function routed to it,
  and the checked forms it calls. A new pin therefore rebuilds only the
  checks that build such programs, not every check that runs the
  compiler. Embedding the sources in the compiler was tried first and
  rejected for that reason, on the owner's speed criterion (2026-12-08).
  Programs that call only `ceil`, `floor`, `fmod` or `sqrt` keep the
  `libm` crate of decision 0007 alone, and link-time optimization keeps
  only the functions a program calls: measured on 2026-12-08, one
  function added 7,872 bytes to a program and all twenty 302,656, and the
  port's compilation, which Cargo stops at LLVM bitcode under link-time
  optimization, added 0.2 to 0.6 seconds to a program's build. The math
  check holds these as budgets (one function at most 16 KiB, twenty at
  most 448 KiB, one less than an eighth of twenty), with a control for
  each. The price against the `libm` crate is about ten times the size:
  `exp` adds 7,872 bytes where it added 704, all twenty 302,656 where
  they added 21,536, mostly CORE-MATH's tables, which compress about 2 to
  1 ([measurements](../plan_context/core-math-size.md)). The application notice bundle
  carries the port's LICENSE and its NOTICE, which gathers the CORE-MATH
  copyright notices of the translated files, and the math check fails
  when a program that links the port ships a bundle without them.
- **Hardware paths for the exact operations:** with the transcendental
  functions in the port, `libm` computes only exact operations: `ceil`,
  `floor`, `fmod`, `sqrt`, and the port's fused multiply-add where the
  target has no instruction for it. It now builds with its default `arch`
  feature, which uses the target's instructions for them (`sqrtsd`, the
  WebAssembly and arm64 rounding and square root instructions, a hardware
  FMA), in place of the `force-soft-floats` feature decision 0007's
  implementation chose while `libm` also computed the transcendental
  functions. On amd64 without the FMA target feature, the `arch` `fma`
  detects the instruction at run time, so the port's fused multiply-adds
  use it on every processor that has one (core_math_rs requires the
  feature). An exact operation has one right result, so the bits are the
  same on every platform, and the math check still compares them across
  all four targets (recorded 2026-12-08, on the owner's speed and quality
  criteria).
- **Inputs whose rounding cannot be established:** CORE-MATH's accurate
  path for `atan2` and `pow` can fail to prove the rounding of a result
  (25 `atan2` inputs are known, none for `pow`), and the C then gives up.
  core_math_rs holds MPFR-verified correctly rounded results for those 25
  and their negations (since its commit 86926a3, pinned from 2026-12-08),
  and the MPFR corpus requires them. On any other such input, the port's
  `try_atan2` and `try_pow` report it with the closest result reached, the
  correctly rounded one or a double next to it. Programs call these
  checked forms and raise `ArithmeticError` on such an input rather than
  return a result that may be off by an ulp. BEAM returns a float there,
  so this is a second deliberate difference, made to be more correct
  (owner decision, 2026-12-08). No known input reaches it now, so the math
  check builds one program against the port with its table of the 25
  bypassed and requires the raise there.
- **Where the translation lives:** the port has its own public repository,
  [core_math_rs](https://github.com/pmarreck/core_math_rs) (owner decision
  2026-12-07), and ExNative pins it as the `core-math-rs` flake input. The
  required `coreMathPort` check runs the port's comparison with the C at
  the pinned revision. Moving the pin reruns that comparison. The
  translated files keep their CORE-MATH notices in that repository, whose
  own check verifies them; `tests/notices/adapted.txt` lists only files
  in this one.
