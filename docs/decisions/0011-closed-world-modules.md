# Closed-world modules

ExNative compiles a closed world. Every module a program can call is
compiled into the executable at build time. A native executable has no code
loader, so it cannot load a module at run time as a BEAM node can. This is a
deliberate difference from standard Elixir (owner decision, 2026-12-05).

`Kernel.apply/3` and `:erlang.apply/3` with a module chosen at run time, such
as a Logger handler module taken from configuration, dispatch among the public
definitions of that name and arity compiled into the program and the matching
Erlang built-in function. Any other module raises `UndefinedFunctionError`
with the same module, function, and arity as BEAM. A call that could reach
`Code` or `Module` evaluation is rejected with `EXN-RUNTIME-CODE`, following
the owner's choice of diagnostics for runtime code loading and evaluation.
A call whose module and argument list are both unknown at build time is
rejected with `EXN-TYPE-UNRESOLVED`.

A module named in configuration must resolve at build time to a module
compiled into the executable. Otherwise the build fails, so the omission is
reported when the program is built rather than when it runs. This covers
`config/runtime.exs` too, which ExNative compiles into code that runs before the
entry point: a module it selects at boot must be one the executable contains.
When the build can see the choices, such as literal modules in each branch, it
checks them. When `runtime.exs` computes a module the build cannot bound, such
as one named by an environment variable, the build reports that a module chosen
at run time must come from a set compiled into the executable (owner, 2026-12-06:
required before Phoenix applications are qualified, since `runtime.exs` is common
in them). The error names
the module and the configuration entry, explains why the module cannot be
loaded later, and lists the ways to fix the build:

```
error[EXN-CONFIG-MODULE]: configuration names module MyApp.Handler
(config :my_app, :handler), which is not compiled into this executable

  ExNative compiles a closed world: every module a program can call is built
  into the executable when you compile it. A native executable has no code
  loader, so it cannot load a module at run time the way a BEAM node can.
  This is a deliberate difference from standard Elixir.

  To fix it, do one of these:
  * add MyApp.Handler to the project or to a dependency the build includes;
  * correct the module name in the configuration;
  * if the module is chosen at run time (config/runtime.exs or an
    environment variable), limit the choice to modules compiled into the
    executable, and name them in build-time configuration.

  See docs/decisions/0011-closed-world-modules.md.
```

Existing atoms follow the same closed world: the runtime atom table starts with
the atoms of every module the compiler receives, so `String.to_existing_atom/1`
succeeds for any atom an embedded BEAM release would know (owner, 2026-12-06).

## Verification on 2026-12-17

The Rust compiler seeds both native and actor executables with atoms
from unused functions, patterns and modules. The application comparison
runs the string-atom-seeds fixture against a fresh pinned VM with both
compiled modules loaded. A name present only as text stays absent. The
unused module contributes no reachable functions.

Runtime dispatch among compiled modules is covered by
`tests/stdlib/native/static_apply.ex` and
`tests/project/dynamic-module-apply/fixture.ex`.

The independent compiler checks configured modules at reached runtime
calls and export queries. The project tests compare the full diagnostic
above, including the path of a selected keyword or map field. For
startup branches that can leave the default in effect, both the
override and the default must resolve. See the [receiver analysis
and remaining scope](../plan_context/singleton-atoms.md#computed-keys-and-export-queries).
