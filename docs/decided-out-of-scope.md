# Tests decided out of scope

Elixir's and OTP's test suites verify ExNative's behavior within its
supported scope ([decision 0010](decisions/0010-independent-implementation.md)).
A test from those suites is excluded only after discussing it with the
project owner. The one exception is a test that is clearly out of scope,
such as one that needs distributed Erlang. Even then, it is logged here,
marked for the owner's review, so no exclusion is silent.

Each entry names the suite, file, and test, gives the reason, and records
whether the owner has reviewed it. Tests that assume BEAM's map order
without meaning to test it are not excluded; they are rewritten to check
contents without depending on order, and each rewrite is logged here too.
Tests whose subject is BEAM's size-dependent map order are logged as will
not fix, since Elixir guarantees no map order (owner, 2026-11-27).

| Date | Suite | Test | Reason | Owner review |
|---|---|---|---|---|
| 2026-11-27 | Elixir 1.20.5 `keyword_test.exs` | "supports optional comma" | Calls `Code.eval_string/1`, which evaluates Elixir source at run time and so needs Elixir's compiler inside the program; a native program has none. The comma syntax itself is parsed by the frontend at compile time. | Pending |
