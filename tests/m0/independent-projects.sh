#!/usr/bin/env bash
set -euo pipefail
sources=$1
fixtures=$sources/m0
decision=$2

# This is the same source tree and sequence of edits as the Mix oracle
# check. This derivation never reads the oracle's output or its _build.
cp -r --no-preserve=mode,ownership "$sources/project/simple" project
project_output() {
  MIX_ENV=$1 exn emit-rust project --native --out-dir "$2"
  build_independent_program "$2"
  "$2/target/debug/exnative-application" >"$2.out"
  printf '%s\n' "$3" >expected
  diff -u expected "$2.out"
  jq -e '.entry=="ProjectEntrypoint.main/0"' "$2/reachability.json"
}
project_output dev development 41
project_output test testing 49
sed -i 's/value \* 2/value * 3/' project/packages/util/lib/util.ex
project_output dev updated 61
mv project/lib project/source
sed -i 's/app: :native_project,/app: :native_project, elixirc_paths: ["source"],/' project/mix.exs
project_output dev configured 61
exn explain-reachability project --native | jq -e '.source_aliases |
  any(.atom=="Elixir.ProjectUtility" and .confirmed_call and (.file|endswith("/helper/lib/helper.ex")))'
project_error() {
  if exn check project --native >stdout 2>stderr; then
    echo "accepted invalid project: $1" >&2
    exit 1
  fi
  grep -F "$1" stderr
}
# Derive independent variants from the working manifest. Install each
# completed input by rename so no case truncates the preceding fixture.
mv project/mix.exs literal.exs
# parser corpus: captured unknown
sed 's/project_helper/unknown/' literal.exs >unknown.exs
capture_parser_source unknown unknown.exs
mv unknown.exs project/mix.exs
project_error 'expected dependency unknown, found project_helper'
# parser corpus: captured cycle
sed 's|packages/helper|.|' literal.exs >cycle.exs
capture_parser_source cycle cycle.exs
mv cycle.exs project/mix.exs
project_error 'cyclic dependency'
# parser corpus: captured custom
sed 's/version:/custom: true, version:/' literal.exs >custom.exs
capture_parser_source custom custom.exs
mv custom.exs project/mix.exs
project_error 'unsupported Mix project definition'

# Evaluate both selectors before following the path. An active dependency
# must still be loaded. Invalid selectors cannot hide behind a matching atom.
# parser corpus: captured missing-profile-dependency
sed 's|deps: \[|deps: [{:absent, path: "missing", only: :test, targets: [:board]}, |' literal.exs >selected.exs
capture_parser_source missing-profile-dependency selected.exs
cp selected.exs project/mix.exs
MIX_ENV=test MIX_TARGET=host exn check project --native
MIX_ENV=dev MIX_TARGET=board exn check project --native
MIX_ENV=test MIX_TARGET=board project_error 'cannot load project dependencies: absent'
for option in 'only: [:dev, 7]' 'targets: [:host, "board"]' 'env: [:prod]' 'unknown: false'; do
  # parser corpus: captured invalid-dependency-selector
  sed "s/path: /$option, path: /" literal.exs >invalid-selector.exs
  capture_parser_source invalid-dependency-selector invalid-selector.exs
  cp invalid-selector.exs project/mix.exs
  MIX_ENV=dev MIX_TARGET=host project_error 'unsupported Mix project definition'
done

# The root's version requirement is mandatory. A path dependency with a
# different version range warns, and a malformed one is always an error.
require_version() {
  # parser corpus: captured elixir-requirement
  sed "s|version: |elixir: \"$1\", version: |" literal.exs >required.exs
  capture_parser_source elixir-requirement required.exs
  cp required.exs project/mix.exs
}
for requirement in '~> 1.20' '>= 1.17.0 and < 2.0.0' '~> 0.9 or >= 1.20.0'; do
  require_version "$requirement"
  exn check project --native
done
require_version '~> 99.0'
project_error ':native_project requires Elixir ~> 99.0'
require_version '1.20'
project_error 'invalid Elixir version requirement'
require_version '!= 1.0.0'
exn check project --native >stdout 2>stderr
grep -F '!= inside Version requirements is deprecated' stderr
exn check project --native --dependency-warnings-as-errors >stdout 2>stderr
grep -F '!= inside Version requirements is deprecated' stderr
for flags in '' '--dependency-warnings-as-errors'; do
  status=0
  exn check project --native --warnings-as-errors ${flags:+"$flags"} >stdout 2>stderr || status=$?
  test "$status" = 1
  grep -F '!= inside Version requirements is deprecated' stderr
  grep -F 'EXN-WARNINGS' stderr | grep -F 'the program has 1 warning'
done
cp literal.exs project/mix.exs
cp project/packages/helper/mix.exs helper-original.exs
# parser corpus: captured dependency-requirement
sed 's/version: /elixir: "~> 99.0", version: /' helper-original.exs >dependency-range.exs
capture_parser_source dependency-requirement dependency-range.exs
cp dependency-range.exs project/packages/helper/mix.exs
exn check project --native >stdout 2>stderr
grep -F ':project_helper requires Elixir ~> 99.0' stderr
exn check project --native --warnings-as-errors >stdout 2>stderr
grep -F ':project_helper requires Elixir ~> 99.0' stderr
for flags in '' '--warnings-as-errors'; do
  status=0
  exn check project --native --dependency-warnings-as-errors ${flags:+"$flags"} >stdout 2>stderr || status=$?
  test "$status" = 1
  grep -F ':project_helper requires Elixir ~> 99.0' stderr
  grep -F 'EXN-WARNINGS' stderr | grep -F '1 dependency warning'
done
# parser corpus: captured dependency-requirement
sed 's/version: /elixir: "invalid", version: /' helper-original.exs >bad-range.exs
capture_parser_source dependency-requirement bad-range.exs
cp bad-range.exs project/packages/helper/mix.exs
project_error 'invalid Elixir version requirement'
cp helper-original.exs project/packages/helper/mix.exs

# Execute private helpers and expand attributes in the manifest without
# loading Mix. Both environments select the same dependency graph.
cp --no-preserve=mode "$fixtures/computed-project/mix.exs" computed.exs
mv computed.exs project/mix.exs
cp -r project/source project/test-source
sed -i 's/IO.puts(:project_atom_helper.adjust(ProjectModel.new(value).value))/IO.puts(:project_atom_helper.adjust(ProjectModel.new(value).value) + 1)/' "$(grep -l "IO.puts(:project_atom_helper.adjust" project/test-source/*.ex)"
project_output dev computed-dev 61
project_output test computed-test 74
sed -i 's/version: @version,/version: @version, custom: true,/' project/mix.exs
project_error 'unsupported Mix project definition'
mv literal.exs project/mix.exs

# Project configuration and computed manifests obey the same policy
# as application code. A path dependency remains ordinary Elixir.
cp -r --no-preserve=mode,ownership "$sources/project/simple" policy
sed -i 's/version: "0.1.0"/version: if(true, do: "0.1.0")/' policy/packages/helper/mix.exs
exn check policy --native
cp policy/mix.exs root-mix.exs
sed -i 's/version: "0.1.0"/version: if(true, do: "0.1.0")/' policy/mix.exs
for source in mix.exs config/config.exs; do
  if [[ $source == config/config.exs ]]; then
    cp root-mix.exs policy/mix.exs
    printf 'config :native_project, :policy, if(true, do: :ok)\n' >>"policy/$source"
  fi
  if EXN_ALLOW_MISSING_ELSE=0 exn check policy --native >stdout 2>stderr; then
    echo "accepted implicit else in $source" >&2
    exit 1
  fi
  grep -F "$source:" stderr | grep -F 'EXN_ALLOW_MISSING_ELSE=1'
  EXN_ALLOW_MISSING_ELSE=1 exn check policy --native
done

# Invalid Erlang sources must stop the project before reachability
# pruning, even if no entry point calls the broken module.
mkdir project/src
erlang_error() {
  printf '%s\n' "$1" >project/src/dependency.erl
  project_error "$2"
  grep -F 'dependency.erl:' stderr
}
erlang_error '-module(other).' 'Erlang module must match its filename'
erlang_error '-module(dependency). -include("other.hrl").' 'missing Erlang header other.hrl'
erlang_error '-module(dependency). -include_lib("absent/include/other.hrl").' 'unknown Erlang header application absent'
erlang_error '-module(dependency). -include("/other.hrl").' 'expected relative Erlang .hrl path'
printf '%s\n' '-define(OUTSIDE, 99).' >outside.hrl
erlang_error '-module(dependency). -include("../../outside.hrl").' 'Erlang header outside application'
mkdir -p project/include project/packages/helper/include
ln -s ../../outside.hrl project/include/link.hrl
erlang_error '-module(dependency). -include("link.hrl").' 'unsupported Erlang header link'
ln -s ../.. project/include/links
erlang_error '-module(dependency). -include("links/outside.hrl").' 'unsupported Erlang header link'
printf '%s\n' '-include("recursive.hrl").' >project/include/recursive.hrl
erlang_error '-module(dependency). -include("recursive.hrl").' 'Erlang include depth exceeded'
printf '%s\n' '-include("../../outside.hrl").' >project/packages/helper/include/bad.hrl
erlang_error '-module(dependency). -include_lib("project_helper/include/bad.hrl").' 'Erlang header outside application'
grep -F 'helper/include/bad.hrl:1:' stderr
# A selected local application can supply records and nested headers.
printf '%s\n' '-define(ANSWER, 42).' >project/packages/helper/include/value.hrl
printf '%s\n' '-include("value.hrl"). -record(result, {value = ?ANSWER}).' >project/packages/helper/include/data.hrl
printf '%s\n' '-module(dependency). -include_lib("project_helper/include/data.hrl").' \
  '-export([answer/0]). answer() -> #result{}.' >project/src/dependency.erl
exn check project --native
erlang_error '-module(dependency). -export([missing/1]).' 'missing exported function missing/1'
erlang_error '-module(dependency). f() -> inspect(ok).' 'undefined Erlang function inspect/1'
printf '%s\n' '-module(dependency). -export([inspect/1]). inspect(X) -> X.' >project/src/dependency.erl
exn check project --native
erlang_error '-module(dependency). quote(X) -> X.' 'conflicts with an Elixir import'
erlang_error '-module(dependency). f() -> #absent{}.' 'unknown record absent'
erlang_error '-module(dependency). f() -> 1 + .' 'expected an Erlang expression'
grep -F 'dependency.erl:1:33:' stderr
printf '%s\n' '-module(dependency). -export([answer/0]). answer() -> 42.' >project/src/dependency.erl
exn check project --native
# Explicit Erlang directories replace src, including the empty list.
# A broken file exposes either accidental discovery or a skipped root.
cp project/mix.exs before-paths.exs
mkdir project/extra
printf '%s\n' '-module(wrong).' >project/extra/bad.erl
select_erlang() {
  # parser corpus: captured erlang-paths
  sed "s|version:|erlc_paths: $1, version:|" before-paths.exs >project/mix.exs
  capture_parser_source erlang-paths project/mix.exs
}
select_erlang '["extra"]'
project_error 'Erlang module must match its filename'
mv project/extra/bad.erl project/src/bad.erl
select_erlang '["extra", "missing"]'
exn check project --native
select_erlang '[]'
exn check project --native
select_erlang '["src"]'
project_error 'Erlang module must match its filename'
select_erlang '[".."]'
project_error 'source path outside application'
select_erlang '["/src"]'
project_error 'unsupported Mix project definition'
select_erlang '"src"'
project_error 'unsupported Mix project definition'
mv project/src/bad.erl bad.erl
mv before-paths.exs project/mix.exs
cp project/source/z_model.ex project/source/duplicate.ex
project_error 'duplicate project module'

# Split the receiver example across three applications.
# The entry file has no dynamic call itself. Its arguments travel through
# a local function and two dependency functions before reaching read/1.
cp -r --no-preserve=mode,ownership "$sources/project/simple" forwarding
cat >forwarding/packages/util/lib/providers.ex <<'EX'
defmodule Independent.First do
  def read(value), do: {"first", value}
end

defmodule Independent.Second do
  def read(value), do: {"second", value}
end
EX
cat >forwarding/packages/helper/lib/forward.ex <<'EX'
defmodule Independent.Forward do
  def send_to(data, receiver), do: dispatch(receiver, data)
  defp dispatch(target, value), do: target.read(value)
end
EX
# Keep the cross-project test in lockstep with the standalone source,
# including its comparison of maps whose keys come from helper functions.
# parser corpus: not compared, this is the entry module of the tracked fixture.
sed -n '/^defmodule Independent.Receivers do$/,$p' "$fixtures/independent-receivers.ex" >forwarding/lib/a_entry.ex
{ cat forwarding/packages/util/lib/providers.ex; echo; cat forwarding/packages/helper/lib/forward.ex; echo; cat forwarding/lib/a_entry.ex; } | diff -u "$fixtures/independent-receivers.ex" -
exn explain-reachability forwarding --native >forwarding.json
jq -e '.source_aliases | map(select(.receiver_argument)) |
  (map(.atom) | sort)==["Elixir.Independent.First","Elixir.Independent.Second"] and
  all(.file|endswith("/lib/a_entry.ex"))' forwarding.json
exn emit-rust forwarding --native --out-dir forwarded
build_independent_program forwarded
forwarded/target/debug/exnative-application >forwarded.out
printf 'first\nsecond\ntrue\ntrue\ntrue\nfalse\ntrue\n' >expected
diff -u expected forwarded.out

# Split the same fixture across files, with the caller sorting first.
mkdir -p injected/lib
cat >injected/mix.exs <<'EX'
defmodule Injected.MixProject do
  use Mix.Project
  def project, do: [app: :injected, version: "0.1.0"]
end
EX
# parser corpus: captured using-helpers
sed '/^defmodule Injected.Entry do$/,$d' "$fixtures/independent-use.ex" >injected/lib/helpers.ex
capture_parser_source using-helpers injected/lib/helpers.ex
# parser corpus: captured using-entry
sed -n '/^defmodule Injected.Entry do$/,$p' "$fixtures/independent-use.ex" >injected/lib/entry.ex
capture_parser_source using-entry injected/lib/entry.ex
cat injected/lib/helpers.ex injected/lib/entry.ex | diff -u "$fixtures/independent-use.ex" -
exn explain-reachability injected --native >injected.json
jq -e '.source_aliases |
  any(.atom == "Elixir.Injected.Shadow.Layouts" and .confirmed_call) and
  (map(select(.atom == "Elixir.Injected.Layouts" and .role != "definition")) |
    all((.file | endswith("/lib/entry.ex")) and (.assumed | not)) and
    map([.role,.confirmed_call,.receiver_argument]) ==
      [["call",true,false],["value",false,true],["value",false,false]])' injected.json

bash "$3" "$decision"
bash "$sources/m0/independent-directories.sh"

# Run the remaining independent project test groups in parallel across a
# bounded worker pool (up to 8 slots, matching NIX_BUILD_CORES). Each slot
# starts from a copy of the warmed shared cargo-target so builds never contend
# on Cargo locks and every job runs in an isolated working directory.
root_dir="$PWD"
pool="$root_dir/.parallel-jobs"
mkdir -p "$pool"
workers="${NIX_BUILD_CORES:-4}"
if (( workers > 8 )); then workers=8; fi
if (( workers < 1 )); then workers=1; fi
for ((s = 1; s <= workers; s++)); do
  mkdir -p "$pool/slot-$s"
  cp -r --reflink=auto "$EXN_INDEPENDENT_ARTIFACTS" "$pool/slot-$s/cargo-target"
done
mkfifo "$pool/slots.fifo"
exec 3<>"$pool/slots.fifo"
for ((s = 1; s <= workers; s++)); do
  printf '%s\n' "$s" >&3
done

# The scripts send a program's stderr to a file and compare without a message, so a
# failure could end a job without a word. Bash sources this file in each script a job
# starts. It prints the first command that failed and the files the script captured.
cat >"$pool/report-failure" <<'REPORT'
set -E
report_failure() {
  local status=$? command=$1 file
  if [[ -e $EXN_FAILURE_REPORTED ]]; then return; fi
  : >"$EXN_FAILURE_REPORTED"
  printf 'FAILED with status %s in %s, line %s: %s\n' "$status" "$PWD" "$2" "${command:0:300}"
  for file in expected actual stdout stderr; do
    if [[ -s $file ]]; then printf -- '--- %s\n' "$file"; head -c 2000 "$file"; fi
  done
} >&2
trap 'report_failure "$BASH_COMMAND" "$LINENO"' ERR
REPORT
# A program that fails with its message in a file only must still be reported.
mkdir "$pool/control"
printf '%s\n' '(' 'cd "$1"' 'if false; then :; fi' \
  'bash -c "echo hidden cause >&2; exit 7" >actual 2>stderr' ')' >"$pool/control/silent.sh"
if BASH_ENV="$pool/report-failure" EXN_FAILURE_REPORTED="$pool/control/reported" \
  bash -euo pipefail "$pool/control/silent.sh" "$pool/control" >"$pool/control/log" 2>&1; then
  echo 'the failing control passed' >&2
  exit 1
fi
if [[ "$(grep -c '^FAILED with status 7 in ' "$pool/control/log")" != 1 ]] ||
  ! grep -Fxq 'hidden cause' "$pool/control/log"; then
  echo 'a silent failure was not reported:' >&2
  cat "$pool/control/log" >&2
  exit 1
fi

declare -a job_pids=()
declare -a job_names=()
run_parallel_job() {
  local name=$1
  shift
  local slot
  read -r -u 3 slot
  local job_dir="$pool/job-$name"
  local log="$pool/$name.log"
  mkdir -p "$job_dir"
  cp -r "$root_dir/configured-handler" "$job_dir/configured-handler"
  cp "$root_dir/expected-config-error" "$root_dir/expected-unbounded-directory" "$job_dir/"
  (
    set -euo pipefail
    trap 'printf "%s\n" "$slot" >&3' EXIT
    cd "$job_dir"
    export EXN_INDEPENDENT_ARTIFACTS="$pool/slot-$slot/cargo-target"
    export BASH_ENV="$pool/report-failure" EXN_FAILURE_REPORTED="$pool/$name.reported"
    "$@"
  ) >"$log" 2>&1 &
  job_pids+=("$!")
  job_names+=("$name")
}

run_config_chain() {
  local m0=$1
  for script in \
    independent-config-written-pairs.sh \
    independent-config-mixed.sh \
    independent-config-refill.sh \
    independent-config-forwarded.sh \
    independent-config-scalars.sh \
    independent-config-absent.sh \
    independent-config-backup.sh \
    independent-config-remote.sh \
    independent-config-incoming.sh \
    independent-config-projected.sh \
    independent-config-updates.sh \
    independent-config-bound.sh \
    independent-config-present.sh \
    independent-config-numeric.sh \
    independent-config-slots.sh \
    independent-config-entries.sh \
    independent-config-branches.sh; do
    bash -euo pipefail "$m0/$script"
  done
}

run_selectors_chain() {
  local sel=$1 m0=$2 br=$3 dest=$4
  bash -euo pipefail "$sel"
  bash -euo pipefail "$m0/independent-imports.sh"
  bash -euo pipefail "$br"
  bash -euo pipefail "$dest"
}

run_two_scripts() {
  bash -euo pipefail "$1"
  bash -euo pipefail "$2"
}

# Schedule longest chains and build-heavy scripts first.
run_parallel_job config-chain run_config_chain "$sources/m0"
run_parallel_job configured-callbacks bash -euo pipefail "$sources/m0/independent-configured-callbacks.sh"
run_parallel_job selectors-chain run_selectors_chain "$4" "$sources/m0" "$7" "$6"
run_parallel_job config-local-pairs bash -euo pipefail "$sources/m0/independent-config-local-pairs.sh"
run_parallel_job config-mailbox-server-self run_two_scripts "$sources/m0/independent-config-mailbox.sh" "$sources/m0/independent-server-self.sh"
run_parallel_job closure-receivers bash -euo pipefail "$sources/m0/independent-closure-receivers.sh"
run_parallel_job closure-defaults bash -euo pipefail "$sources/m0/independent-closure-defaults.sh"
run_parallel_job registry-callbacks bash -euo pipefail "$sources/m0/independent-registry-callbacks.sh"
run_parallel_job computed-directories bash -euo pipefail "$sources/m0/independent-computed-directories.sh"
run_parallel_job stored bash -euo pipefail "$8"
run_parallel_job positions bash -euo pipefail "${10}" "$fixtures/positions.ex"
run_parallel_job fetched bash -euo pipefail "$5"
run_parallel_job overwrite bash -euo pipefail "$9"
run_parallel_job read-order bash -euo pipefail "$sources/m0/independent-read-order.sh"
run_parallel_job fetch-callbacks bash -euo pipefail "$sources/m0/independent-fetch-callbacks.sh"
run_parallel_job fetch-snapshots-defaults run_two_scripts "$sources/m0/independent-fetch-snapshots.sh" "$sources/m0/independent-fetch-defaults.sh"
run_parallel_job runtime-fetch bash -euo pipefail "$sources/m0/independent-runtime-fetch.sh"
run_parallel_job on-load bash -euo pipefail "$sources/m0/independent-on-load.sh"
run_parallel_job runtime-tools bash -euo pipefail "$sources/m0/independent-runtime-tools.sh" "$sources/m0/runtime-tools.ex" "${11}"
run_parallel_job callback-message bash -euo pipefail "$sources/m0/independent-callback-message.sh"
run_parallel_job config-map-rows bash -euo pipefail "$sources/m0/independent-config-map-rows.sh"
run_parallel_job config-pair-rows bash -euo pipefail "$sources/m0/independent-config-pair-rows.sh"
run_parallel_job config-endpoints bash -euo pipefail "$sources/m0/independent-config-endpoints.sh"

failed=0
for i in "${!job_pids[@]}"; do
  if ! wait "${job_pids[$i]}"; then
    echo "=== FAILED independent-projects job: ${job_names[$i]} ===" >&2
    cat "$pool/${job_names[$i]}.log" >&2
    failed=1
  fi
done
exec 3>&-
if (( failed != 0 )); then
  exit 1
fi

# The dependency declares two defaults. The project overrides only one.
cp -r --no-preserve=mode,ownership "$sources/project/appenv" appenv
cat >expected <<'TEXT'
"hello"
nil
7
{:ok, [max: 10, min: 1]}
:error
{:fast, 3}
"changed"
nil
1
:auto
5
{:error, {:already_loaded, :native_env}}
{:error, {:already_loaded, :env_helper}}
EnvHelper
TEXT
for target in native actor; do
  exn emit-rust appenv "--$target" --out-dir "env-$target"
  build_independent_program "env-$target"
  "env-$target/target/debug/exnative-application" >actual
  diff -u expected actual
done
cat >appenv/packages/env_helper/mix.exs <<'EX'
defmodule EnvHelper.MixProject do
  use Mix.Project
  def project, do: [app: :env_helper, version: "0.1.0"]
  def application, do: [env: [mode: :fast, level: read_level()]]
end
EX
if exn check appenv --native >stdout 2>stderr; then
  echo 'accepted an unevaluated application default' >&2
  exit 1
fi
grep -F 'unsupported Mix project definition' stderr

# A direct exception call must select the formatter even when the project
# never calls File.copy/2. The separate Mix probe uses the same source.
exn emit-rust "$sources/project/file-helper-overlay" --native --out-dir copy-error
build_independent_program copy-error
copy-error/target/debug/exnative-application >copy-error.out
printf '%s\n' 'could not copy from "from" to "to": no such file or directory' >copy-error.expected
diff -u copy-error.expected copy-error.out
