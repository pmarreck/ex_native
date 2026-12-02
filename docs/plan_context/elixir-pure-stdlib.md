# Independent Elixir library modules

The owner chose a five-module follow-on to the collection milestone. Each module will use independent implementations, existing ExNative-native operations and Elixir-owned helpers. Elixir syntax can lower to an Erlang BIF name in the frontend. Those operations must execute as native primitives. No fixture may rely on executing Erlang library functions or on the separate Erlang standard-library work.

| Module | Scope and implementation route |
| --- | --- |
| `Base` | All 40 documented arities, including Base16, Base32 and Base64 alphabets, URL and hex variants, validation, padding, ignored whitespace, and exact failure behavior. Uses binary operations and bounded bit arithmetic. |
| `Version` | Parsing, comparison and formatting, requirement compilation and matching, pre-release policy, and publicly observable struct, exception and protocol behavior. Uses an ASCII parser and native data structures. |
| `OptionParser` | Parsing, head parsing, shell-style splitting, conversion to argv, and errors. Use a byte scanner with the existing native atom table and Elixir collection operations. |
| `Range` | Constructors, size, shifts, splits, disjointness, and list conversion. Use existing integer and range operations and implement traversal without an Erlang library dependency. |
| `MapSet` | All 18 documented arities and the collection protocols they exercise. Extend the existing native map storage to cover set operations. Verify exact term identity and compare unordered results by membership. |

Derive public arities, including defaults, from the pinned Elixir 1.20.5 docs. Match the callable surface and relevant struct and protocol behavior. For each module, compare directly called arities against pinned BEAM in the normal native program path, using upstream tests and deterministic input grids for behavior the upstream suite does not cover. Require zero original definitions, macro expansions, and unmeasured macro functions in those native reports. A negative control must fail if a required arity is reached only through a different test call or if original code enters the program. Keep the prior collection qualification and full `./test` mandatory.

The initial inventory and source-dependency audit are in `docs/local/20261202-elixir-stdlib/`. [Existing stdlib verification contract](own-stdlib.md) · [Pinned Elixir test sources](https://github.com/elixir-lang/elixir/tree/v1.20.5/lib/elixir/test/elixir)
