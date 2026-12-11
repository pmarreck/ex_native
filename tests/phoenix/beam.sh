#!/usr/bin/env bash
set -uo pipefail

source_tree=$1
dependencies=$2
lexbor=$3
out=$4
release=$5
release_smoke=$6
release_script=$7
work=$(mktemp -d "$TMPDIR/exnative-phoenix-beam.XXXXXXXX") || exit
log=$work/check.log
started=no

fail() {
    printf 'Phoenix BEAM reference check failed: %s\n' "$*" >&2
    [[ ! -f $log ]] || cat "$log" >&2
    [[ ! -f $work/postgres.log ]] || cat "$work/postgres.log" >&2
    exit 1
}

cleanup() {
    local status=$? pid=unknown
    trap - EXIT
    if [[ $started == yes ]]; then
        read -r pid < "$PGDATA/postmaster.pid" || status=1
        {
            printf 'Stopping test-owned PostgreSQL data directory %s\n' "$PGDATA"
            ps -p "$pid" -o pid,lstart,args
        } >> "$work/process-cleanup.audit" 2>&1
        pg_ctl -D "$PGDATA" -m fast -w -t 30 stop >> "$log" 2>&1 || status=1
    fi
    exit "$status"
}
trap cleanup EXIT

run() {
    "$@" >> "$log" 2>&1 || fail "command failed: $*"
}

mkdir -p "$work/project" "$work/home" "$work/socket" "$out" || exit
export HOME=$work/home
export MIX_HOME=$HOME/mix
export HEX_HOME=$HOME/hex
export MIX_ENV=test
export HEX_OFFLINE=1
export PGDATA=$work/postgres
export PGHOST=$work/socket
export MIX_DEPS_PATH=$work/project/deps
export MIX_BUILD_PATH=$work/build
export XDG_CONFIG_HOME=$HOME/config
export XDG_DATA_HOME=$HOME/data
export XDG_STATE_HOME=$HOME/state
export XDG_CACHE_HOME=$HOME/cache
export XDG_RUNTIME_DIR=$work/runtime
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" || exit
mkdir -m 700 "$XDG_RUNTIME_DIR" || exit
cp -r --no-preserve=mode,ownership "$source_tree/." "$work/project/" || exit
cp -r --no-preserve=mode,ownership "$dependencies/." "$MIX_DEPS_PATH" || exit
cd "$work/project" || exit
cmp -s mix.lock "$MIX_DEPS_PATH/exnative.fixture.lock" || fail 'source lock differs from pinned dependency bundle'

# LazyHTML's source build otherwise clones Lexbor during compilation. Stage
# the exact upstream commit and link its separately built static library.
makefile=$MIX_DEPS_PATH/lazy_html/Makefile
sed -i '/^$(LEXBOR_LIB):/,$d' "$makefile" || exit
sed -i \
    -e "s|^LEXBOR_LIB :=.*|LEXBOR_LIB := $lexbor/lib/liblexbor_static.a|" \
    -e "s|^CPPFLAGS += -I\$(LEXBOR_DIR)/source|CPPFLAGS += -I$lexbor/include|" \
    "$makefile" || exit
grep -Fq "LEXBOR_LIB := $lexbor/lib/liblexbor_static.a" "$makefile" || fail 'Lexbor library patch missing'
grep -Fq "CPPFLAGS += -I$lexbor/include" "$makefile" || fail 'Lexbor include patch missing'
if grep -q 'git clone\|git fetch' "$makefile"; then fail 'network fetch remains in native build'; fi

# parser corpus: not compared, as only Elixir reads it: the generated app runs on BEAM here.
cat >> config/config.exs <<'ELIXIR'

config :elixir_make, :force_build, lazy_html: true
config :esbuild,
  path: System.fetch_env!("EXN_TEST_ESBUILD_PATH"),
  version: System.fetch_env!("EXN_TEST_ESBUILD_VERSION")
config :tailwind,
  path: System.fetch_env!("EXN_TEST_TAILWIND_PATH"),
  version: System.fetch_env!("EXN_TEST_TAILWIND_VERSION")
ELIXIR
# parser corpus: not compared, as only Elixir reads it: the generated app runs on BEAM here.
cat >> config/test.exs <<'ELIXIR'

config :exnative_phoenix, ExNativePhoenix.Repo,
  socket_dir: System.fetch_env!("PGHOST"),
  username: "fixture",
  password: nil,
  pool_size: 4
ELIXIR

run mix deps.compile
run initdb -D "$PGDATA" -U fixture --auth=trust --no-locale --encoding=UTF8
socket_escaped=${PGHOST//\\/\\\\}
socket_escaped=${socket_escaped//\'/\'\'}
printf "\nlisten_addresses = ''\nunix_socket_directories = '%s'\n" "$socket_escaped" >> "$PGDATA/postgresql.conf" || exit
started=yes
run pg_ctl -D "$PGDATA" -l "$work/postgres.log" -w -t 30 start
# fetchMixDeps intentionally prunes Git checkout metadata. Nix verifies the
# complete dependency tree hash; the exact source lock is checked above.
# Preload these compiled dependencies using the standard Nix Mix convention.
run mix do deps.loadpaths --no-deps-check + test --seed 0
run mix do deps.loadpaths --no-deps-check + assets.deploy
[[ -s priv/static/assets/js/app.js && -s priv/static/assets/css/app.css &&
   -s priv/static/cache_manifest.json ]] || fail 'compiled assets or digest manifest missing'
run bash "$release_smoke" "$release" "$release_script"
grep -Fxq 'Result: 9 passed' "$log" || fail 'expected all five generated tests and four counter tests to pass'
grep -Fx 'Result: 9 passed' "$log" > "$out/exunit.txt" || exit
printf 'Generated Phoenix, LiveView events, PostgreSQL updates and rollback passed\n' > "$out/result"
cat "$out/result" "$out/exunit.txt"
