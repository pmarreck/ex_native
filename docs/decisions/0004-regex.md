# 4. Investigate an optional PCRE2 adapter

## Optional native matching

Keep `Regex` compatible with Elixir. Its PCRE2 bytecode interpreter
reports heap limits and recursion loops as misses, as OTP 28 does.
Elixir's `Regex.compile!/1` takes source. Passing an existing regex
raises `FunctionClauseError`.

In compiled Elixir, `ExNative.Regex.jit!/1` takes an ordinary regex
and returns a separate handle for `ExNative.Regex.match?/2` and
`ExNative.Regex.run/2`. It raises `RuntimeError` if machine code
cannot be generated. The nonraising `jit/1` returns `{:ok, handle}`
or `{:error, message}`. Reject unsupported targets during compilation.
Select the JIT archive only for programs that reach this extension.
Compile under exclusive ownership and preserve all aliases to the
original regex. Callers pay the extra compilation cost on each call
to `jit/1` or `jit!/1` and should retain the handle for repeated use.

Actors inside one executable can share the immutable compiled pattern.
Messages, Tasks and GenServer state keep it alive until the last owner
releases it. Inspecting the handle or the tagged result shows the source
and options inside `#ExNative.Regex<…>`. Inspecting the underlying
`re_pattern` shows `#ExNative.RegexProgram<opaque>`. Neither form exposes
a native address. ETS rows and wire formats cannot store these handles.
Send source and options to other executables and compile there.

PCRE2 10.47 stores the result of its first executable allocation test
in a non-atomic static. Run `PCRE2_JIT_TEST_ALLOC` through `OnceLock`
before allowing concurrent JIT compilation.

Allocate a match context and growable 32 KiB to 1 MiB JIT stack on
first use per thread. Neither belongs to the shared pattern. Matching
is synchronous without callouts. If allocation fails, PCRE2 can still
match using its default 32 KiB stack. Each match has private match data.

[PCRE2's JIT manual](https://www.pcre.org/current/doc/html/pcre2jit.html)
documents different match counts and no interpreter depth limit. These
differences are observable even on successful matches, so JIT requires
an explicit choice. Retry a JIT stack overflow once with `PCRE2_NO_JIT`
and the original input, offset and options. For the handle, only `PCRE2_ERROR_NOMATCH`
means there was no match. Preserve UTF and resource errors and report
unexpected statuses instead of treating them as misses.

## Initial investigation

OTP 28 uses PCRE2. The pinned oracle reports PCRE2 10.47 and accepts the lookbehind plus named-capture fixture in `tests/m0/run.sh`. Elixir's Unicode data version is 17.0.0. Regex Unicode behavior follows the regex engine and adapter options, which need their own checks. [OTP 28 PCRE2 migration](https://beta.erlang.org/docs/28/apps/stdlib/re_incompat.html)

Evaluate a Nix-pinned, statically linked PCRE2 with an optional Rust binding in M5. Start with the upstream `pcre2` crate and inspect option coverage before choosing the binding layer. It offers MIT or Unlicense terms. PCRE2 uses BSD terms with a redistribution exception. Include applicable third-party notices in any release that ships the engine. [Rust binding](https://github.com/BurntSushi/rust-pcre2) · [PCRE2 license](https://github.com/PCRE2Project/pcre2/blob/main/LICENCE.md)

Pin the native candidate after checking maintenance status, musl linking, and differential coverage. Compare captures and indexes, replacement, UTF and invalid bytes, Unicode classes, lookaround, and option handling on the pinned BEAM. Verify that applications without reachable regex operations omit the engine. M0 selects no native regex dependency.
