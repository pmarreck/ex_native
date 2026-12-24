# Keyed map hashing

Native persistent maps hash their keys with a hash keyed by a secret chosen
at random once per process. A native server keeps maps keyed by data an
attacker controls, such as request parameters, decoded JSON, and headers.
With a fixed, publicly known hash, an attacker can choose keys that all land
in the same part of the map, so every lookup and update degrades to a linear
scan. A secret key makes those collisions impractical to construct.

An optimization pass replaced the keyed hash with a fixed multiplicative
hash, which was several times cheaper per key and helped cut a nested map
benchmark from 67 to 52 ms. That change was not accepted. Flood resistance
stays, and performance work on hashing must keep it.

Consequences:

- Results a program observes must not depend on the secret. Inspection,
  comparison, equality, and pattern matching never consult the hash.
  Map iteration order is unspecified in Elixir and Erlang; native maps
  iterate in the order `--map-order` selects, described below, and never
  in an order derived from the secret.
- Iteration order is a build setting, `--map-order`, resolved through the
  layers of [decision 0009](0009-configuration.md), by the owner's choice
  (2026-11-27). No map's observable behavior changes with its size; a
  representation may change with size only where that affects speed
  alone.
  - `canonical` (alias `maybe-beam`), the default: every map iterates in
    Erlang term order (number < atom < reference < function < port < pid
    < tuple < map < list < bitstring), an integer before an equal float
    (`1` before `1.0`), and atoms by name, at every size. The order is a
    function of the map's contents alone, the same in every run and on
    every machine, so equal maps print, iterate, encode, and hash
    identically. Maps are stored hashed; the first iteration after a
    change sorts the new keys and caches the order until the next change.
    The owner confirmed this default on 2026-12-23. The promise to programs
    is that equal maps behave the same, as in Elixir. The order itself stays
    unspecified, so programs must not rely on it.
  - `insertion`: every map iterates in the order its keys were first added.
    The fastest iteration, but equal maps built in different orders
    iterate, print, and encode differently.
  - `hash`: no order is kept, so inserts and deletes are cheapest and
    memory is least; maps iterate in hash order, which may differ between
    runs and machines.

  Pinned BEAM's order, measured 2026-11-27 on OTP 28.5 (scripts compared
  `Map.keys/1` of maps built in different orders, in repeated runs):

  | Map | BEAM's order |
  |---|---|
  | up to 32 keys | Erlang term order, `1` before `1.0` |
  | up to 32 keys, atom keys | the order this VM created the atoms, not their names |
  | atoms inside keys, such as `{:a}` | by name |
  | 33 keys or more | BEAM's internal hash; for strings it depends only on contents and is stable between runs, for atoms it changes with their creation order |

  BEAM's order is therefore canonical within one VM but not reproducible:
  atom keys depend on the VM's atom creation history (boot, module loading,
  and the program's own history), which a native program does not have,
  and maps over 32 keys depend on an internal hash that matching would
  mean re-deriving from BEAM's source, which
  [decision 0010](0010-independent-implementation.md) excludes, and which
  may change between OTP releases. `canonical` gives BEAM's exact order
  for every map of up to 32 keys without atom keys, and otherwise a
  documented canonical order of its own; hence the alias. Code relies on
  canonicity, not on BEAM's particular order. In every mode, equal maps
  have equal hashes. `term_to_binary/1` encodes maps in iteration order,
  and its `:deterministic` option sorts them in any mode. Elixir's own
  tests that assume BEAM's particular order without meaning to test it
  are rewritten to check contents, and tests whose subject is BEAM's
  particular order are logged as will not fix.
- Since no map hash needs to match BEAM's, the hash is chosen by
  measurement on short and long keys among fast seeded hashes, such as
  foldhash, aHash, rapidhash, and xxh3, against the current SipHash, with
  a cryptographic hash such as BLAKE3 measured too though its fixed cost
  per call favors long inputs. Keys that may come from outside the program
  keep a seeded, flooding-resistant hash; keys the taint analysis proves
  internal may use the fastest unseeded one. Each candidate is a new
  vendored crate, so it must win measurably.
- Printing follows the same rule. `inspect/1,2` and error messages show a
  map in its own order, which need not match Elixir's printed order,
  since Elixir does not guarantee that either. `IO.inspect/1,2` sorts
  map keys by term order, because its readers expect sorted output, when
  the keys have an exact native term order, and otherwise prints the
  map's own order. `custom_options: [sort_maps: true]` is Elixir's
  documented promise of sorted output, so a map whose keys cannot be
  sorted exactly natively is rejected there.
- Hashing should be as fast as it can be without giving up the secret:
  - The secret is created once per process rather than once per map.
  - Small maps need no hash at all. They can search their entries by
    equality, so hashing, and the exposure it guards, starts only where
    maps grow large.
  - A key is hashed once per operation, and stored hashes can avoid
    rehashing when the map reorganizes.
  - Binary keys, the realistic attack vector, use SipHash-1-3 or a hash
    with comparable published resistance to collision attacks.
  - Fixed-width keys use the same keyed hash as binaries. A keyed
    universal hash, such as multiply-add-shift with a secret multiplier,
    bounds collisions only for an attacker who cannot see hash values, and
    a map's iteration order follows its hashed layout, so any program that
    echoes a large map, as JSON or through `inspect`, reveals that order.
    A keyed pseudorandom function such as SipHash holds up when its
    outputs are observed.
- Replacing the keyed hash with an unkeyed or weakly keyed one is a change
  to this decision and needs the project owner's approval, whatever the
  measured speedup.

The nested report test compares IO.inspect on a tuple containing a map
to explicit sorting on the same tuple. Both levels have atom keys in
reverse order. The result of IO.inspect also matches the original input.
The actor comparison on 2026-12-18 checked the output against explicit
sorting in pinned Elixir with one, two and four native workers.

### Map rendering, 2026-12-18

Kernel.inspect and diagnostic text now keep iteration order. The output
call decides whether to sort, so the same renderer can format nested maps
in either order. IO.inspect uses exact native key order. An explicit
request for Elixir's sort_maps still requires proof that ordinary term
order can sort the keys without ties. The negative controls include
signed zero, equal integer and float keys, and a possible struct tag.

The independent-report program observes the same nested value through
both calls, both explicit sorting settings and a missing-key error.
The upstream comparisons request sorting for literals whose insertion
order differs from the order of an OTP flat map. The separate test of
VM atom creation order remains in place. The independent program checks
the raw order of binary keys including a non-UTF-8 key.
