# Configuration

Compiler settings resolve through layers, highest first:

1. A command-line argument, such as `--actor` or `--prefer-safe`.
2. An environment variable: `EXN_TARGET` (`native` or `actor`) and
   `EXN_PREFER` (`safe`, `unsafe`, or `default`).
3. The project configuration, `exnative.json` at the project root: the
   directory that holds `mix.exs`, or for a single-file build, the
   directory that holds the file. A project can check in the settings it
   always needs, such as the actor target for a Phoenix application.
4. The global configuration, `config.json` in the configuration
   directory: `EXN_CONFIG_DIR` when set, otherwise
   `$XDG_CONFIG_HOME/exnative`, `~/.config/exnative`, or
   `%APPDATA%\exnative` on Windows.
5. The built-in default. There is no default target; without one from a
   higher layer the compiler asks for `--native` or `--actor`. The
   default safety preference is each runtime alternative's measured
   default (see [decision 0008](0008-unsafe-code.md)).

The files are JSON objects, read with the compiler's existing JSON
library. A missing file is an empty layer. An unreadable file, a malformed
one, an unknown value, or an invalid environment variable is an error that
names its source, never ignored. Unknown keys are preserved when a file is
rewritten, so a newer compiler's settings survive an older one.

`--save` (also spelled `--persist`) writes the settings given on that
command line to the project configuration, and `--save-global` (also
`--persist-global`) writes them to the global configuration. Saving to
the project is the default because it affects only that project; for a
single-file build that means `exnative.json` beside the file, where the
same build reads it. Writes are atomic, through a temporary file and a
rename. `exn config` (also `exn configs`) shows each setting's
value and the layer it came from, and where the global and project files
live and whether they exist.
