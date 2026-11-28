# Build manifest in executables

Every native executable carries a manifest of how it was built, and
`exn inspect BINARY` prints it as text or JSON, so nobody has to guess
which settings produced a binary (owner request, 2026-11-27).

- **Contents:** the compiler revision label (`rN-abcdef`) and target; each
  resolved setting, such as the target, safety preference, and map
  behavior, with the layer it came from (argument, environment, project,
  global, or default); the safe or unsafe side chosen for each runtime
  alternative; enabled runtime features and capabilities; and each map
  layout's hash decision with its reason.
- **Format:** a JSON document behind a fixed marker and length in a static
  byte array the program keeps, which needs no `unsafe` and is found the
  same way in ELF, Mach-O, and PE files. `exn inspect` locates the marker
  and validates the length.
- **Privacy:** binaries are shipped to other people, so the manifest holds
  no absolute paths, user names, or machine names.
