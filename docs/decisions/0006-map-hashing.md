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
  Map iteration order is unspecified in Elixir and Erlang, and native maps
  use whatever order is fastest, such as insertion order for small maps
  and the hashed layout for large ones, so it can differ from BEAM and
  between runs. Nothing sorts entries to imitate BEAM's order.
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
