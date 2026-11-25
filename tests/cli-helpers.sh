# shellcheck shell=bash
# Shared helpers for the Nix-backed Bash test runners.

die() {
    printf 'ExNative %s check failed: %s\n' "$check_name" "$*" >&2
    exit 1
}

setup() {
    check_name=$1
    work=$(mktemp -d -t "exnative-$check_name-XXXXXXXX") || exit
    trap 'rm -rf -- "$work"' EXIT
    cd -- "$work" || exit
    stdout=$work/stdout
    stderr=$work/stderr
    expected=$work/expected
    test_env=(PATH="$PATH" HOME="$work" TMPDIR="$work" LANG=C.UTF-8 'ERL_FLAGS=+S 2:2')
}

run() {
    local wanted=$1 status=0
    shift
    env -i "${test_env[@]}" timeout "${test_timeout:-30s}" "$@" >"$stdout" 2>"$stderr" || status=$?
    if [[ $status != "$wanted" ]]; then
        cat "$stdout" "$stderr" >&2
        die "expected exit $wanted, got $status from $*"
    fi
}

expect_bytes() {
    printf '%s' "$2" >"$expected" || die 'could not write expected output'
    cmp -s "$1" "$expected" || { diff -u "$expected" "$1" >&2; die "unexpected output in ${1##*/}"; }
}

last_diagnostic() {
    local code=$1 message=$2
    tail -n 1 "$stderr" |
        jq -e --arg code "$code" --arg message "$message" \
            '.code == $code and .message == $message' >/dev/null ||
        { cat "$stderr" >&2; die 'unexpected compiler diagnostic'; }
}
