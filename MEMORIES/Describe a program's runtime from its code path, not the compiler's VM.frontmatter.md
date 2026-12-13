---
description: "Describe the program's runtime from the code path, never from what the compiler's own VM has loaded, or the output varies with the compiler's work."
datetime: 2026-12-12T18:43:31-05:00 # EST
tags: [frontend, beam, code-path, all-available, generated-rust, determinism, early-cutoff, undefined-function-error, reductions, performance]
---
The frontend listed the modules "a node running this project could load"
from `:code.all_available()` in its own VM. That also returns every
module the VM has loaded: the frontend's own (from its bootstrap
directory), ExNative's standard library and native helpers (compiled in
memory, file `[]`), and Elixir's `elixir_compiler_N` modules, which
it creates to evaluate code, one more for each such compile. The
generated Rust carried the list, so it changed with how much the frontend
compiled: storing the standard library compiled shrank seven project
checks' Rust by 97 to 339 bytes, and a call to a missing function of a
frontend module said "undefined or private" where Elixir says the module
"is not available".

List `:erlang.pre_loaded()` and the BEAM files of each `:code.get_path()`
directory (`:erl_prim_loader.list_dir/1`, as `:code.all_available/0`
does), and add the program's own modules explicitly, since a single file
compiles them in memory. Filtering `:code.all_available()` by each
file's directory instead, with `Path.expand`, gave the same 1,758
modules for three times the reductions (930 against 300 thousand), which
made a small program's frontend a fifth more work.
The same holds for any fact about the target the compiler reads from its
own process: the compiler's VM is not the program's.

Evidence: commit "List only the modules a node running the program could
load" (2026-12-12), and the static apply check's two added cases.
