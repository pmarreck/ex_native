# Choosing map hashing from key taint

Hash flooding needs an attacker who controls map keys. Rather than a user
setting or a source annotation, which a dependency's source could use to
override an application's safety and which advertise weaker settings in
open code, the compiler decides per map layout from where the keys come
from, as the owner proposed after Ruby's tainting (2026-11-27). Ruby
tracked taint at run time on each value; ExNative's whole-program analysis
can decide it at compile time, with no run-time cost.

- **Sources:** standard input and files, command-line arguments and the
  environment, sockets, messages and terms from BEAM, results of C calls,
  and anything else that enters from outside the program. Values derived
  from tainted values are tainted, including text parsed into integers.
- **Decision:** a map layout whose keys may be tainted uses the keyed hash
  of [decision 0006](../decisions/0006-map-hashing.md). A layout whose
  keys are provably untainted uses a fast hash. Anything the analysis
  cannot prove clean counts as tainted.
- **Atom keys:** runtime binary and charlist conversions share the native
  atom table. Track an atom derived from externally supplied text as tainted
  unless the compiler can prove that the key is drawn from a fixed internal
  set. Layouts with that proof can use a perfect hash over the set. Emit a
  build note when an atom creation call can consume outside input.
- **Granularity:** the decision is per layout, so one tainted instance makes
  every map of that layout keyed. Values that cross process boundaries
  stay tainted unless the analysis follows them.
- **Visibility:** each layout's decision and the evidence for it go into the
  build manifest that `exn inspect` reads (docs/plan_context/build-manifest.md).

Taint decides the hash only. Iteration order is a separate setting.
