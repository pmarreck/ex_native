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
