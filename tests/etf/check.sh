#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
applications=$(realpath -e "$2") && peer=$(realpath -e "$3") || exit
job_runner=$(realpath -e "$4") && prime_job=$(realpath -e "$5") && job_oracle=$(realpath -e "$6") || exit
setup etf

artifact() {
    jq -er --arg application "$1" --arg kind "$2" '.[$application][$kind]' "$applications"
}

check_graph() {
    local evidence
    evidence=$(artifact "$1" evidence) || exit
    jq -e "$2" "$evidence/reachability.json" >/dev/null || die "unexpected graph for $1"
}

bounded=$(artifact bounded executable) && binary=$(artifact binary executable) &&
    integer=$(artifact integer executable) && atom=$(artifact atom executable) &&
    term=$(artifact term executable) || exit
run 0 elixir "$peer" "$bounded" "$binary" "$integer" "$atom" "$term"
for line in 'Framed ETF worker, supervisor restart, and opaque fields passed' \
    'Framed ETF binary payloads and opaque fields passed' \
    'Framed ETF arbitrary-precision integers and opaque fields passed' \
    'Framed ETF atoms and opaque fields passed' 'Framed ETF tuples, lists, and maps passed'; do
    grep -Fxq "$line" "$stdout" || die "missing BEAM peer result $line"
done
check_graph bounded '(.capabilities | has("etf-worker")) and (.dependencies | index("tokio") == null)'
check_graph binary '(.adapters | has("ExNative.ETF.serve_binary/1")) and
    (.capabilities | has("etf-worker")) and (.dependencies | index("tokio") == null)'
check_graph integer '(.adapters | has("ExNative.ETF.serve_integer/1")) and (.dependencies == ["ibig"])'
check_graph atom '(.adapters | has("ExNative.ETF.serve_atom/2")) and (.dependencies == [])'
check_graph term '(.adapters | has("ExNative.ETF.serve_term/2")) and (.dependencies == ["ibig"])'
prime=$(artifact prime executable) || exit
run 0 elixir -r "$job_runner" -r "$prime_job" "$job_oracle" "$prime"
expect_bytes "$stdout" $'Correlated ETF jobs and supervised port replacement matched pinned BEAM\n'
expect_bytes "$stderr" $'ETF: integer outside i64\n'
check_graph prime '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []'

# Keep arbitrary bytes in files. Each argument is the escaped text for one frame.
write_frames() {
    local destination=$1 encoded size header
    shift
    {
        for encoded; do
            printf '%b' "$encoded" >payload || exit
            size=$(wc -c <payload) || exit
            printf -v header '\\x%02x\\x%02x\\x%02x\\x%02x' \
                "$((size >> 24 & 255))" "$((size >> 16 & 255))" "$((size >> 8 & 255))" "$((size & 255))"
            printf '%b' "$header" && cat payload || exit
        done
    } >"$destination" || exit
}

verify_frames() {
    run 0 "$1" <requests
    cmp -s "$stdout" replies || die "wrong ETF reply from $1"
}

expect_rejection() {
    run 1 "$1" <requests
    [[ ! -s $stdout ]] || die "malformed ETF request produced output: $2"
    grep -Fq "$2" "$stderr" || { cat "$stderr" >&2; die "missing ETF error $2"; }
}

reject_frame() {
    write_frames requests "$2"
    expect_rejection "$1" "$3"
}

request='\x83\x68\x03\x77\x07request'
reply='\x83\x68\x03\x77\x05reply'
opaque='\x68\x02\x6d\x00\x00\x00\x03A\x00B\x64\x00\x01\xe9'
write_frames requests "$request"'\x61\x00'"$opaque" "$request"'\x61\x00'"$opaque"
write_frames replies "$reply"'\x61\x01'"$opaque" "$reply"'\x61\x01'"$opaque"
verify_frames "$bounded"

empty='\x6d\x00\x00\x00\x00'
write_frames requests "$request$empty$opaque" "$request"'\x4d\x00\x00\x00\x03\x08\x00\xffA'"$opaque"
write_frames replies "$reply"'\x6d\x00\x00\x00\x02\x00\xff'"$opaque" \
    "$reply"'\x6d\x00\x00\x00\x05\x00\xffA\x00\xff'"$opaque"
verify_frames "$binary"
reject_frame "$binary" "$request"'\x61\x00\x6a' 'expected binary'
reject_frame "$binary" "$request"'\x4d\x00\x00\x00\x01\x03\xe0\x6a' 'expected byte-aligned binary'
reject_frame "$binary" "$request"'\x6d\x00\x00\x00\x05\x20\x6a' 'truncated term'

printf -v padding '%255s' ''
ff=${padding// /\\xff}
zeros=${padding// /\\x00}
small_max='\x6e\xff\x00'"$ff"
large_min='\x6f\x00\x00\x01\x00\x00'"$zeros"'\x01'
negative_large='\x6f\x00\x00\x01\x00\x01'"$zeros"'\x01'
negative_small='\x6e\xff\x01'"$ff"
write_frames requests "$request$small_max$opaque" "$request$negative_large$opaque"
write_frames replies "$reply$large_min$opaque" "$reply$negative_small$opaque"
verify_frames "$integer"
reject_frame "$integer" "$request"'\x6e\x01\x02\x01\x6a' 'invalid bignum sign'

write_frames requests "$request"'\x64\x00\x01\xe9'"$opaque" "$request"'\x77\x02\xc3\xa9'"$opaque" \
    "$request"'\x73\x01\xe9'"$opaque" "$request"'\x76\x00\x02\xc3\xa9'"$opaque"
atom_reply=$reply'\x77\x04done'$opaque
write_frames replies "$atom_reply" "$atom_reply" "$atom_reply" "$atom_reply"
verify_frames "$atom"
reject_frame "$atom" "$request"'\x77\x06absent' 'atom is not declared for this worker'
reject_frame "$atom" "$request"'\x77\x01\xff' 'invalid UTF-8 atom'

transform=$request'\x68\x03\x77\x09transform'
binary_key='\x6d\x00\x00\x00\x01k'
map_entry=$binary_key'\x6c\x00\x00\x00\x01\x61\x09\x6b\x00\x02\x01\x02'
single_map='\x74\x00\x00\x00\x01'
expected_entry=$binary_key'\x6c\x00\x00\x00\x03\x61\x0a\x61\x02\x61\x03\x6a'
write_frames requests "$transform$single_map$map_entry$empty$opaque"
write_frames replies "$reply"'\x68\x04\x77\x06result'"$single_map$expected_entry$empty"'\x68\x02\x61\x01\x6a'"$opaque"
verify_frames "$term"
reject_frame "$term" "$request"'\x68\x00' 'tuple arity does not match the schema'
reject_frame "$term" "$transform"'\x74\xff\xff\xff\xff' 'truncated map entries'
reject_frame "$term" "$transform"'\x74\x00\x00\x00\x02'"$map_entry$map_entry$empty$opaque" 'duplicate map key'
reject_frame "$term" "$transform$single_map$binary_key"'\x6c\x00\x00\x00\x01\x61\x09\x61\x04'"$empty$opaque" 'expected a proper list'

printf '\x00\x00\x00\x00' >requests
expect_rejection "$bounded" 'frame length is outside'
printf '\x01\x00\x00\x01' >requests
expect_rejection "$bounded" 'frame length is outside'
printf '\x00\x00\x00' >requests
expect_rejection "$bounded" 'failed to fill whole buffer'
reject_frame "$bounded" "$request"'\x61\x00\x68\x01' 'truncated elements'
reject_frame "$bounded" "$request"'\x61\x00\x6a\x6a' 'trailing bytes'
reject_frame "$bounded" "$request"'\x61\x00\x50' 'unsupported term tag'
reject_frame "$bounded" "$request"'\x6e\x08\x00\xff\xff\xff\xff\xff\xff\xff\x7f\x6a' 'result outside i64'

cat >noisy-worker.ex <<'ELIXIR'
defmodule NoisyWorker do
  @compile {:no_warn_undefined, ExNative.ETF}
  def main, do: ExNative.ETF.serve_int64(&advance/1)
  defp advance(value) do
    IO.puts("would corrupt the reply")
    value + 1
  end
end
ELIXIR
run 1 exn check noisy-worker.ex --native --entry NoisyWorker.main/0 --diagnostics json
jq -e '.code == "EXN-ETF" and .span.line == 5' "$stderr" >/dev/null ||
    { cat "$stderr" >&2; die 'unexpected effectful worker diagnostic'; }

printf 'Framed ETF scalar and structured payloads and BEAM supervision passed\n'
