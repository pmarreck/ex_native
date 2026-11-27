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
  Native map iteration order is documented as unspecified and can follow
  the hashed layout, so it can differ between runs; making iteration follow
  BEAM's order is separate work, and until then programs must not depend
  on it.
- Hashing should be as fast as it can be without giving up the secret:
  - The secret is created once per process rather than once per map.
  - Small maps need no hash at all. They can search their entries by
    equality, so hashing, and the exposure it guards, starts only where
    maps grow large.
  - A key is hashed once per operation, and stored hashes can avoid
    rehashing when the map reorganizes.
  - Binary keys, the realistic attack vector, use SipHash-1-3 or a hash
    with comparable published resistance to collision attacks.
  - Fixed-width keys such as integers and atom identifiers may use a keyed
    universal hash with the secret as its parameter, but only where the
    code states the construction and the collision guarantee it relies on,
    and the map consumes the bits that guarantee covers.
- Replacing the keyed hash with an unkeyed or weakly keyed one is a change
  to this decision and needs the project owner's approval, whatever the
  measured speedup.
