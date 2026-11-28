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

Implementation notes (2026-11-27):

- An environment variable set to the empty string counts as unset, so
  `EXN_TARGET= exn build ...` falls through to the files.
- A relative `XDG_CONFIG_HOME` is ignored, as the XDG specification says.
- Saving with no setting on the command line is an error, not an empty
  write. A file that cannot be read or parsed is left as it is.
- A configuration file that is a symbolic link stays one; its target is
  replaced. A rewritten file keeps its permissions, and a new one is
  readable by others, like other project files.
- `exn config [PATH]` takes the project directory or source file (default
  the current directory), the same setting options as a build, `--save`
  and `--save-global` to write them first, and `--json` for a JSON report,
  which also makes its errors JSON diagnostics. It lists the keys a file
  holds that this compiler does not use.
- The WASI compiler reads no configuration and needs its target on the
  command line, since its host grants it only the paths it compiles.
- Each setting is a variant of one enumeration whose properties are
  exhaustive matches, so a new setting cannot be added without its
  variable, accepted values, and description. `prefer` joins `target`
  when the runtime alternatives registry of decision 0008 lands, and
  `map-order` when the map representations of decision 0006 do.
