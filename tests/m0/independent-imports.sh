#!/usr/bin/env bash
set -euo pipefail

# A nested file can win a setting between two writes in its caller.
# Every occurrence below has the same atom. Only the winning source
# location is a receiver, including when the caller writes again.
mkdir -p imports/{config/sub,lib}
cp configured-handler/mix.exs imports/mix.exs
cp inherited/lib/main.ex imports/lib/main.ex
cat >imports/config/config.exs <<'EX'
import Config
handler = MyApp.Other
config :my_app, :options, handler: handler
import_config "sub/#{config_env()}.exs"
config :my_app, :options, label: MyApp.Missing
EX
cat >imports/config/sub/test.exs <<'EX'
import Config
handler = MyApp.Other
config :my_app, :options, handler: handler
EX
winner() {
  MIX_ENV=test exn explain-reachability imports --native | jq -e --arg file "$1" '
    .source_aliases | map(select(.config_receiver)) |
    length == 1 and (.[0].file | endswith($file)) and .[0].line == 2 and
    .[0].role == "value" and .[0].config_path == ["my_app","options","handler"]'
}
winner /sub/test.exs
cat >imports/config/config.exs <<'EX'
import Config
handler = MyApp.Other
config :my_app, :options, handler: handler
import_config "sub/#{config_env()}.exs"
config :my_app, :options, label: MyApp.Missing
config :my_app, :options, handler: handler
EX
winner /config/config.exs

# All three names are identical. The selected branch may resume after
# an import and override its write. A local reassignment stays inside it.
cat >imports/config/config.exs <<'EX'
import Config, warn: false
app = :my_app
key = :options
handler = MyApp.Other
if config_env() == :test do
  handler = MyApp.Other
  import_config "sub/test.exs"
  unless config_target() == :host do
    config app, key, handler: handler
  else
    :ok
  end
else
  config app, key, handler: handler
end
config app, key, label: MyApp.Missing
EX
selected_site() {
  MIX_ENV=${1%-*} MIX_TARGET=${1#*-} exn explain-reachability imports --native |
    jq -e --arg file "$2" --argjson line "$3" '
      .source_aliases | map(select(.config_receiver)) |
      length == 1 and (.[0].file | endswith($file)) and .[0].line == $line and
      .[0].atom == "Elixir.MyApp.Other" and .[0].config_path == ["my_app","options","handler"]'
}
selected_site dev-host /config/config.exs 4
selected_site test-host /sub/test.exs 2
selected_site test-board /config/config.exs 6

# A guarded pattern shadows an outer name with the same atom. The
# selected branch can suspend and resume in the middle of a clause.
cat >imports/config/config.exs <<'EX'
import Config
handler = MyApp.Other
case MyApp.Other do
  handler when is_atom(handler) ->
    cond do
      config_env() != :test ->
        config :my_app, :options, handler: handler
      config_target() == :board ->
        import_config "sub/test.exs"
        config :my_app, :options, handler: handler
      true ->
        import_config "sub/test.exs"
    end
  _ ->
    import_config "unreachable.exs"
end
config :my_app, :options, label: handler
EX
selected_site dev-host /config/config.exs 3
selected_site test-host /sub/test.exs 2
selected_site test-board /config/config.exs 3

invalid_import() {
  if MIX_ENV=test exn check imports --native >stdout 2>stderr; then
    echo "accepted invalid configuration import: $1" >&2
    exit 1
  fi
  grep -F "$1" stderr
}
cat >imports/config/config.exs <<'EX'
import Config
import_config "sub/test.exs"
import_config "./sub/../sub/test.exs"
EX
invalid_import 'recursively'
cat >imports/config/config.exs <<'EX'
import Config
import_config "sub/test.exs"
EX
cat >imports/config/sub/test.exs <<'EX'
import Config
handler = MyApp.Other
config :my_app, :options, handler: handler
import_config "../config.exs"
EX
invalid_import 'recursively'
cat >imports/config/sub/test.exs <<'EX'
import Config
import_config "missing.exs"
EX
invalid_import 'sub/missing.exs'
cat >imports/config/sub/test.exs <<'EX'
import Config
import_config "../../../configured-handler/config/config.exs"
EX
invalid_import 'configuration outside application'
cat >imports/config/sub/test.exs <<'EX'
import Config
config :my_app, :options, handler: if(true, do: MyApp.Other)
EX
invalid_import 'EXN_ALLOW_MISSING_ELSE=1'
grep -F 'sub/test.exs:' stderr
EXN_ALLOW_MISSING_ELSE=1 MIX_ENV=test exn check imports --native

# Literal and computed manifests use the same config path. The earlier
# invalid file at the default location must now be completely ignored.
cat >imports/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0", config_path: "settings/build.exs"]
end
EX
invalid_import 'settings/build.exs'
mkdir imports/settings
cat >imports/settings/build.exs <<'EX'
import Config
config :my_app, :options, handler: MyApp.Other, label: MyApp.Missing
EX
MIX_ENV=test exn explain-reachability imports --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  length == 1 and (.[0].file | endswith("/settings/build.exs")) and
  .[0].line == 2 and .[0].config_path == ["my_app","options","handler"]'
cat >imports/settings/runtime.exs <<'EX'
import Config
config :my_app, :options, handler: MyApp.Other
EX
MIX_ENV=test exn explain-reachability imports --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  length == 1 and (.[0].file | endswith("/settings/runtime.exs")) and
  .[0].line == 2 and .[0].config_path == ["my_app","options","handler"]'
cat >imports/settings/runtime.exs <<'EX'
import Config
config :my_app, :options, handler: if(true, do: MyApp.Other)
EX
invalid_import 'EXN_ALLOW_MISSING_ELSE=1'
grep -F 'settings/runtime.exs:' stderr

# Only the exact default path is optional. Mix treats an equivalent
# spelling as an explicit request to read a file.
mkdir -p absent/lib
cat >absent/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0", config_path: "config/config.exs"]
end
EX
cat >absent/lib/main.ex <<'EX'
defmodule MyApp do
  def main, do: :ok
end
EX
exn check absent --native
cat >absent/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0", config_path: "./config/config.exs"]
end
EX
if exn check absent --native >stdout 2>stderr; then
  echo 'accepted explicitly selected missing configuration' >&2
  exit 1
fi
grep -F 'config/config.exs:' stderr

# Optional dependencies must still exist when selected directly. A
# compile-only edge must be resolved even though startup won't use it.
mkdir -p flags/lib
cp absent/lib/main.ex flags/lib/main.ex
invalid_flag() {
  if exn check flags --native >stdout 2>stderr; then
    echo 'unexpected success loading dependency flags' >&2
    exit 1
  fi
  grep -F "$1" stderr
}
cat >flags/mix.exs <<'EX'
defmodule Flags.MixProject do
  use Mix.Project
  def project, do: [app: :flags, version: "0.1.0", deps: [{:missing, path: "missing", optional: true}]]
end
EX
invalid_flag 'cannot load project dependencies: missing'
cat >flags/mix.exs <<'EX'
defmodule Flags.MixProject do
  use Mix.Project
  def project, do: [app: :flags, version: "0.1.0", deps: [{:missing, path: "missing", runtime: false}]]
end
EX
invalid_flag 'cannot load project dependencies: missing'
cat >flags/mix.exs <<'EX'
defmodule Flags.MixProject do
  use Mix.Project
  def project, do: [app: :flags, version: "0.1.0", deps: [{:bad, path: "bad", runtime: :maybe}]]
end
EX
invalid_flag 'unsupported project options'
cat >flags/mix.exs <<'EX'
defmodule Flags.MixProject do
  use Mix.Project
  def project, do: [app: :flags, version: "0.1.0", deps: [{:bad, path: "bad", optional: 1}]]
end
EX
invalid_flag 'unsupported project options'
