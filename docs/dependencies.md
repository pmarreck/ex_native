# Dependency licenses

ExNative project source is available under the [MIT License](../LICENSE).
The pinned Linux AMD64 compiler, generated applications, and differential
fixtures also use components with their own terms, listed below.

## Generated applications

| Component | Pin | Source license | Where it is used |
| --- | --- | --- | --- |
| Rust standard library | Nightly 2026-11-15, commit `5f4effd57950` | MIT or Apache-2.0 | All application profiles |
| Rust `compiler_builtins` | Same Rust toolchain | `MIT AND Apache-2.0 WITH LLVM-exception AND (MIT OR Apache-2.0)` in the pinned manifest | Low-level runtime routines selected by the toolchain |
| musl | 1.2.6 | MIT, with additional notices in `COPYRIGHT` | Rust's bundled static libc, and the pinned builds of the native C helpers |
| glibc | 2.44 | LGPL-2.0-or-later for GNU C Library code, with component-specific terms in `LICENSES` | Shared runtime dependency of the explicit `--dynamic` profile |
| `ibig` | 0.3.6 | MIT or Apache-2.0 | Reached arbitrary-precision integer paths |
| `unicode-segmentation` | 1.12.0 | MIT or Apache-2.0 | Reached Unicode grapheme paths |
| `libm` | 0.2.16 | MIT | Reached `ceil`, `floor`, `fmod` and `sqrt`, and the software fused multiply-add of `core_math_rs` |
| [`core_math_rs`](https://github.com/pmarreck/core_math_rs), a Rust translation of [CORE-MATH](https://core-math.gitlabpages.inria.fr/) | 0.1.0 at the revision in [the Nix pins](../flake.lock) | MIT, with CORE-MATH's copyright notices in its `NOTICE` | Reached transcendental `:math` functions, correctly rounded |
| Tokio | 1.48.0 | MIT | Actor target |
| `dlmalloc` | 0.2.14 | MIT or Apache-2.0 | Small native builds with reached persistent map updates |
| mimalloc | 3.5.3 | MIT in the pinned source's `LICENSE` and allocator source headers | Static `--fast` allocator |
| PCRE2 | 10.47 | BSD-3-Clause with the PCRE2 exception | Reached regex paths on Linux, macOS, and WASI, with JIT disabled |
| Ryu from Erlang/OTP (`d2s.c`) | 28.5.0.8 | BSL-1.0 or Apache-2.0, with BSL-1.0 selected in the Nix derivation | Reached float formatting paths on Linux, macOS, and WASI |
| `to_chars` from Microsoft's STL, which OTP's `d2s.c` includes (`to_chars.h`) | 28.5.0.8 (STL msvc-build-tools-14.50) | Apache-2.0 WITH LLVM-exception AND BSL-1.0; Microsoft Corporation and Ulf Adams | The same float formatting paths |

MPFR and GMP are test-only inputs for checking portable math against independently rounded binary64 results.

The application lock fragments also pin `cfg-if` 1.0.5, `libc` 0.2.191,
`static_assertions` 1.1.0, and `pin-project-lite` 0.2.18 under MIT or Apache-2.0.
The small allocator fragment includes the platform-conditional `windows-link`
0.2.1 and `windows-sys` 0.61.2 under the same alternatives. The rebuilt small
sysroot uses Rust's own standard-library dependency graph. Its source
distribution has crate manifest licenses and component notices, including Zlib
for `foldhash`, MIT or Apache-2.0 for `hashbrown`, and the license
alternatives listed by the manifests for the other target-specific crates.

The Linux amd64 SDK includes the pinned Rust `wasm32-wasip1` standard
library and its self-contained WASI libc. Its Rust component notices include
the redistribution terms and the exact source archive metadata. Wasmtime is
used for testing the generated modules. An application can run in any
compatible WASI Preview 1 runtime.

The macOS ARM64 SDK includes license and source records for its relocated
frontend libraries and Rust tools. The Windows AMD64 SDK includes notices
and source provenance for the Windows Elixir and OTP distributions, Rust's
MinGW components, and the vendored crates. [macOS SDK](macos-sdk.md) [Windows SDK](windows-sdk.md)

The compiler's reached dependency report is available from
`exn explain-reachability SOURCE --entry Module.main/0 --native`. An
`exn emit-rust` build exposes the generated `Cargo.toml` and `Cargo.lock`.
The Nix application builder records the Cargo metadata for the chosen program
in its evidence output. Inspect that graph and the linked native libraries
when preparing the notices for a particular binary. User-supplied C archives
and shared objects carry their own terms.

Build the application notice bundle with `nix build .#application-notices`.
It contains ExNative's MIT notice, pinned Rust and C runtime notices, and the
Cargo licenses from the application lock fragments. The manifest identifies each crate and
`SHA256SUMS` covers every file in the bundle. The casing-table notice uses the
Unicode 17.0 release source and its database readme.
[Unicode 17.0 release](https://github.com/unicode-org/unicodetools/releases/tag/final-17.0-20250910)

## Compiler and test inputs

- The experimental expander validates literal regex patterns with the static 8-bit library from
  [the PCRE2 10.50 fork](https://github.com/pmarreck/pcre2/commit/1c0ad21a03f3a45e953424d90bed51fb4c6e00cb)
  (BSD-3-Clause with the PCRE2 exception). Build it with
  `nix build .#frontend-pcre2`. Generated programs still use 10.47. The expander also
  links an isolated 10.47 serializer for the bytecode exposed by `/E`.
  Its PCRE2 symbols stay private to that wrapper.
- The compiler's [Cargo lockfile](../Cargo.lock) includes its build-time and
  platform-specific dependencies. The pinned crate manifests are predominantly
  MIT or Apache-2.0. `zmij` is MIT, `memchr` is Unlicense or MIT,
  `unicode-ident` also requires Unicode-3.0, and `linux-raw-sys`, `rustix`,
  `wasip2`, and `wit-bindgen` offer additional Apache-2.0 with LLVM-exception
  alternatives. `r-efi` also offers LGPL-2.1-or-later.
- The frontend uses Elixir 1.20.5 and Erlang/OTP 28.5.0.8, each under
  Apache-2.0 at the project level, with notices for bundled components in
  their respective source distributions.
  The frontend's Elixir package carries a backport of the upstream Mix
  port-reuse fix. The SDKs use the same patched Mix lock module.
  [Upstream change](https://github.com/elixir-lang/elixir/commit/b703302cd1fc91dd1b2df51659daf9b8d6053776)
  The Myers diff runtime (`list_myers.rs` and `list_myers_nested.rs`)
  adapts the pinned Elixir list search and edit compaction.
  ExNative's parser, which the compiler links and parses with, adapts the
  grammar actions, helper functions and warnings of Elixir's
  `elixir_parser.yrl` and runs on tables generated from it, and its table
  generator, which stays outside the compiler, adapts the conflict
  resolution of OTP's `yecc.erl`. Its lexer adapts the bidi skeleton of
  Elixir's `security.ex` and the order in which `elixir_tokenizer.erl`
  tries simpler spellings, and holds the wording of the tokenizer's
  errors and warnings from `elixir_tokenizer.erl`,
  `elixir_interpolation.erl` and `unicode/tokenizer.ex`, and that of its
  lint of confusable identifiers. The
  parser writes the token a syntax error names as yecc's `yeccpre.hrl`
  and OTP's `io_lib.erl` and `io_lib_pretty.erl` do. It writes floats
  in such a token with a port of OTP's Ryu shortest-digits writer:
  `d2s.c`, under Apache-2.0 or BSL-1.0, and the Microsoft STL
  `to_chars.h` it includes, under Apache-2.0 WITH LLVM-exception AND
  BSL-1.0.
  These files and functions keep their upstream notices in the
  source, as [the list of adapted files](../tests/notices/adapted.txt)
  records and the `upstreamNotices` check verifies. The texts of the
  licenses those notices name are in [LICENSES](../LICENSES/) and
  [LICENSE](../LICENSE), which the same check requires.
  The native case tables are generated from Elixir's Unicode 17.0 casing
  implementation. The atom inspection tables come from the Unicode 17.0
  identifier and script properties in the same source distribution. The
  parser's confusable table comes from its Unicode 17.0 `confusables.txt`,
  and its compatibility decompositions from OTP's Unicode 16.0 data. It
  includes the Unicode data and associated notices. The lexer's Unicode
  tables carry the notices of the data they are generated from: OTP's
  Unicode 16.0 files under Unicode-3.0, as OTP's `vendor.info` declares
  them, and Elixir's Unicode 17.0 files under the
  LicenseRef-scancode-unicode text that Elixir's ORT curations name for
  them. Both texts are in LICENSES, and the `upstreamNotices` check holds
  the tables' notices.
- The grapheme rules test uses Unicode 16.0 Indic conjunct properties.
  [Pinned data](https://www.unicode.org/Public/16.0.0/ucd/DerivedCoreProperties.txt)
  [Unicode license](https://www.unicode.org/license.txt)
- The upstream differential extractor retains the SPDX headers from the
  Apache-2.0 Elixir test sources. The separately retained snippets use their
  [BSD 3-Clause license](../tests/snippets/LICENSE).
- [core_math_rs](https://github.com/pmarreck/core_math_rs), the
  MIT-licensed Rust port of [CORE-MATH](https://core-math.gitlabpages.inria.fr/),
  is pinned in [the Nix pins](../flake.lock). The `coreMathPort` check
  compares it bit for bit with the MIT-licensed CORE-MATH C at the
  revision it pins, checks the CORE-MATH notices of its translated files,
  and builds it for every ExNative target. The compiler copies its
  sources into the programs that call a transcendental `:math` function ([decision 0014](decisions/0014-correctly-rounded-math.md)).
- Wasmtime 50.0.1 runs the WASI application fixture during qualification. It
  uses Apache-2.0 with the LLVM exception and is a development test input.
- QEMU 11.1.2 runs the Linux arm64 application fixture during qualification.
  The pinned user-mode package is a development test input under GPL-2.0-or-later.
- The Phoenix reference uses the MIT-licensed `phx_new` 1.8.17 generator and
  the dependency versions in [its Mix lockfile](../tests/phoenix/mix.lock).
  These inputs support the BEAM reference and compatibility tests; they are
  not added to every ExNative executable. The reference release retains a
  link to its dependency source bundle and those packages' license records.
  LazyHTML's test parser builds against the Apache-2.0 Lexbor revision
  `244b84956a6dc7eec293781d051354f351274c46`, pinned in the
  [reference builder](../nix/phoenix-acceptance.nix).
- The [Nix pins](../flake.lock), [Rust toolchain](../rust-toolchain.toml),
  [C runtime builder](../nix/c-runtime.nix), and
  [application builder](../nix/application.nix) identify the canonical sources.

The release check still requires a complete compatibility matrix and the
actual license notices for the distributed artifacts.
