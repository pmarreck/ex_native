#!/usr/bin/env bash
set -euo pipefail
checker=$1 oracle=$2 reports=$3
compare() {
  jq -ne --slurpfile reference "$1" -f "$checker" "${@:2}"
}
compare "$oracle" "$reports"/*.json

# Expansion can replace a traced Process call with an Erlang primitive.
# The trace alone cannot predict which calls survive or which values
# become receivers. Preserve the verified coverage, counting repeated
# targets just once per source occurrence.
coverage() {
  local calls=$1 receivers=$2 both=$3
  shift 3
  jq -se --argjson calls "$calls" --argjson receivers "$receivers" --argjson both "$both" '
    def count_sites: unique_by([.file,.line,.column,.atom,.role]) | length;
    ([.[][] | select(.confirmed_call)] | count_sites) >= $calls and
    ([.[][] | select(.receiver_argument)] | count_sites) >= $receivers and
    ([.[] | group_by(.atom) | select(any(.[]; any(.receiver_argument) and
      any(.role == "value" and (.receiver_argument | not))))] | length) >= $both
  ' "$@"
}
coverage 2223 297 43 "$reports"/*.json

# Keep two uses of the same atom distinct. Each mutation must fail for
# the intended reason, including loss of a whole program.
mkdir controls
cat >controls/reference <<'JSON'
{"sample":{"file":"app.ex","sites":[[1,1,"Elixir.Server","call"],[1,14,"Elixir.Server","value"]]}}
JSON
jq -n 'def site($col; $role):
  {file:"app.ex", line:1, column:$col, atom:"Elixir.Server", role:$role,
   assumed:false, confirmed_call:($role=="call"), confirmed_struct:false,
   receiver_argument:false, config_receiver:false, config_path:null};
  [site(1;"call"), site(14;"value")]' >controls/original
cp controls/original controls/sample.json
compare controls/reference controls/sample.json

reject() {
  local expected=$1
  shift
  if compare controls/reference "$@" >controls/stdout 2>controls/stderr; then
    echo "accepted an invalid report, expected $expected" >&2
    exit 1
  fi
  grep -Fq "$expected" controls/stderr
}
for edit in 'del(.[1])' '. + [.[1]]' '.[1].role = "call"' '.[1].column = 1' '.[1].atom = "Elixir.Other"'; do
  jq "$edit" controls/original >controls/sample.json
  reject 'source role mismatch for sample' controls/sample.json
done
jq '.[1].confirmed_call = true' controls/original >controls/sample.json
reject 'invalid source roles for sample' controls/sample.json
reject 'missing programs sample' /dev/null
coverage 1 0 0 controls/original
jq '.[0].confirmed_call = false' controls/original >controls/sample.json
if coverage 1 0 0 controls/sample.json >controls/stdout; then
  echo "accepted loss of a confirmed call" >&2
  exit 1
fi
grep -Fxq false controls/stdout
# The same spelling can be data and a receiver in one program. Erasing
# the receiver should fail each of the two coverage requirements.
jq '. + [.[1] | .column = 28 | .receiver_argument = true]' controls/original >controls/shared.json
coverage 1 1 1 controls/shared.json
for required in '1 0' '0 1'; do
  read -r receivers shared <<<"$required"
  if coverage 1 "$receivers" "$shared" controls/original >controls/stdout; then
    echo "accepted loss of receiver evidence ($required)" >&2
    exit 1
  fi
  grep -Fxq false controls/stdout
done
