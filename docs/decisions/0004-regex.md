# 4. Investigate an optional PCRE2 adapter

OTP 28 uses PCRE2. The pinned oracle reports PCRE2 10.47 and accepts the lookbehind plus named-capture fixture in `tests/m0/run.py`. Elixir's Unicode data version is 17.0.0. Regex Unicode behavior follows the regex engine and adapter options, which need their own checks. [OTP 28 PCRE2 migration](https://beta.erlang.org/docs/28/apps/stdlib/re_incompat.html)

Evaluate a Nix-pinned, statically linked PCRE2 with an optional Rust binding in M5. Start with the upstream `pcre2` crate and inspect option coverage before choosing the binding layer. It offers MIT or Unlicense terms. PCRE2 uses BSD terms with a redistribution exception. Include applicable third-party notices in any release that ships the engine. [Rust binding](https://github.com/BurntSushi/rust-pcre2) · [PCRE2 license](https://github.com/PCRE2Project/pcre2/blob/main/LICENCE.md)

Pin the native candidate after checking maintenance status, musl linking, and differential coverage. Compare captures and indexes, replacement, UTF and invalid bytes, Unicode classes, lookaround, and option handling on the pinned BEAM. Verify that applications without reachable regex operations omit the engine. M0 selects no native regex dependency.
