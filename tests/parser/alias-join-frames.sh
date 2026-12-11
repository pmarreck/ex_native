#!/usr/bin/env bash
# alias-join-frames.sh FRONTEND TESTS OUT JOBS: runs the current frontend on
# every program under TESTS/m2, TESTS/m5 and TESTS/stdlib (each `.ex` and
# `.exs` file but Mix's `mix.exs`), and writes, for each, the exchange's file
# table and its remote calls and structs as alias-join reads them
# (crates/exnative-syntax-tools/src/bin/alias-join.rs) into OUT/NAME. A program
# the frontend cannot compile fails the run.
set -euo pipefail

frontend=$1
tests=$2
out=$3
jobs=$4
mkdir -p "$out"

one() {
    local frontend=$1 tests=$2 out=$3 program=$4
    local name=${program//\//_}
    local dir=$out/$name
    local work
    work=$(mktemp -d)
    mkdir "$dir"
    if ! (cd "$work" && elixir -r "$frontend/capture.exs" -r "$frontend/bindings.exs" \
        -r "$frontend/closures.exs" -r "$frontend/enumerable_delegates.exs" \
        -r "$frontend/exchange.exs" "$frontend/main.exs" \
        "$tests/$program" "$work/frame") > "$work/frontend.log" 2>&1; then
        echo "frontend failed on $program:" >&2
        tail -n 20 "$work/frontend.log" >&2
        return 1
    fi
    local frame=$work/frame
    # A frame is EXNF, a 16-bit version (2), then the file table and the
    # packet, each with a 32-bit big-endian length.
    local header high low a b c d files packet
    [[ $(head -c 4 "$frame") == EXNF ]] || { echo "$program: bad frame magic" >&2; return 1; }
    header=$(od -An -tu1 -j4 -N6 "$frame")
    read -r high low a b c d <<<"$header"
    [[ $high == 0 && $low == 2 ]] || { echo "$program: frame version $high.$low" >&2; return 1; }
    files=$((a << 24 | b << 16 | c << 8 | d))
    header=$(od -An -tu1 -j$((10 + files)) -N4 "$frame")
    read -r a b c d <<<"$header"
    packet=$((a << 24 | b << 16 | c << 8 | d))
    section() {
        dd if="$frame" iflag=skip_bytes,count_bytes skip="$1" count="$2" bs=1M status=none
    }
    section 10 "$files" | jq -r '.[]' > "$dir/files.txt"
    section $((14 + files)) "$packet" | jq -r '
        .. | objects | select(has("span") and has("node"))
        | select((.node.kind == "call" and .node.module != null) or .node.kind == "struct")
        | [.node.kind, .node.module, (.node.name // ""), ((.node.args // []) | length),
           .span.file, .span.line, .span.column, (if .span.end_column then 1 else 0 end)]
        | @tsv' > "$dir/nodes.tsv"
    rm -r "$work"
}
export -f one

cd "$tests"
find m2 m5 stdlib \( -name '*.ex' -o -name '*.exs' \) ! -name mix.exs | LC_ALL=C sort > "$out/programs.txt"
test -s "$out/programs.txt"
xargs -P "$jobs" -I{} bash -c 'one "$@"' _ "$frontend" "$tests" "$out" {} < "$out/programs.txt"
echo "$(wc -l < "$out/programs.txt") programs"
