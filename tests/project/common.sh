#!/usr/bin/env bash
# Setup and helpers shared by the parts of the project-loading check. The
# flake runs each part as its own derivation, so that their builds run in
# parallel, and projectLoading measures what their programs take from
# original code together (tests/project/aggregate.sh).
#
# Usage, from a part: source "$2/common.sh" "$@", where the part takes
# HELPERS FIXTURES OUT VENDOR FRONTEND ACTOR_VENDOR. FRONTEND is the packaged
# frontend, whose capture.exs and project.exs load its compiled modules.
set -uo pipefail
source "$1" || exit
fixtures=$2
out=$3
vendor=$4
frontend=$5
actor_vendor=$6
setup project
mkdir -p "$work/cargo" || exit
cat > "$work/cargo/config.toml" <<TOML
[source.crates-io]
replace-with = "vendored"
[source.vendored]
directory = "$vendor"
TOML
test_env+=(CARGO_HOME="$work/cargo"
    "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes${EXN_PROJECT_RYU_LIB_DIR:+ -Lnative=$EXN_PROJECT_RYU_LIB_DIR}")

check_json() {
    jq -e -s "$1" "$stderr" >/dev/null || { cat "$stderr" >&2; die 'unexpected project diagnostic'; }
}

build_generated() {
    local name=$1
    shift
    # Like every command, Rust compilation ends only when it stops using CPU
    # or at the backstop, and run budgets the size of the Rust it compiles.
    run 0 env "$@" cargo build --manifest-path "$work/$name/Cargo.toml" \
        --frozen --release --target x86_64-unknown-linux-musl
}

mkdir -p "$work/cargo-actor" || exit
cat > "$work/cargo-actor/config.toml" <<TOML
[source.crates-io]
replace-with = "vendored"
[source.vendored]
directory = "$actor_vendor"
TOML

# Erlang dependencies are translated and compiled natively. Failures must
# report what Elixir reports, up to the stacktrace.
erlangdep=$work/erlangdep
erl_build() {
    local name=$1
    shift
    run 0 exnative emit-rust "$erlangdep" --native "$@" --diagnostics json --out-dir "$work/$name"
    check_json 'all(.[]; .severity != "error")'
    deadline_beam_dump=0 build_generated "$name"
}
# The report up to the first stacktrace line; BEAM frames start with the
# application and version, and built-in function frames have no source
# location, while native frames start with the source file. BEAM pads the
# blank lines of a function clause report, which the native report, like
# the other checks, does not reproduce.
error_report() {
    sed -E -e '/^    (\([a-z_][a-z0-9_]* [0-9][^)]*\) |[^ (]+:[0-9]+: )/,$d' -e 's/[[:space:]]+$//' "$stderr"
}

# Ends a part: every program it emitted must have its reachability report,
# which goes to OUT/programs for projectLoading to measure, beside the
# outputs the part compared with BEAM.
finish_part() {
    local manifest program name count=0
    mkdir -p "$out/programs" || exit
    for manifest in "$work"/*/Cargo.toml; do
        [[ -e $manifest ]] || continue
        program=${manifest%/Cargo.toml}
        name=${program##*/}
        [[ -f $program/reachability.json ]] || die "emitted program $name has no reachability report"
        mkdir -p "$out/programs/$name" && cp "$program/reachability.json" "$out/programs/$name/" || exit
        count=$((count + 1))
    done
    ((count > 0)) || die 'project-loading part emitted no programs'
    for program in "$work"/*.native.out; do
        [[ -e $program ]] || continue
        cp "$program" "$out/" || exit
    done
    printf '%s\n' "$1"
}

# Keep comparisons with a single worker configuration independent of
# the build machine's CPU count. Leave native programs' environments
# empty except for the intentionally unusable PATH.
run_project_output() {
    local -a settings=()
    case "$1" in
        native) ;;
        actor) settings+=(EXN_WORKER_THREADS=2) ;;
        *) die "unknown project target $1" ;;
    esac
    run 0 env -i PATH=/unavailable "${settings[@]}" "$2"
}
