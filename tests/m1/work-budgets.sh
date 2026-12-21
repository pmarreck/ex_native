#!/usr/bin/env bash
# Controls for the work budgets of cli-helpers.sh
# (docs/plan_context/work-budgets.md). Each case runs a check in its own
# shell, with a copy of the helpers whose table is in a scratch directory
# and whose instruction counter is a stand-in that reports a fixed count, a
# stand-in compiler that reports the frontend work it is given, and a cargo
# that builds nothing. It expects the check to pass or to fail for its
# reason. tests/m1/count-work.sh controls the real counter.
# Usage: work-budgets.sh HELPERS
set -uo pipefail
helpers=$1
source "$helpers" || exit
setup work-budgets
copy=$work/helpers
budgets=$copy/work-budgets.tsv
crate=$work/crate
mkdir "$copy" "$work/bin" "$crate" "$crate/src" || exit
cp "$helpers" "$copy/cli-helpers.sh" || exit
# Writes the script on stdin to FILE, run by this bash: the Nix sandbox has
# no /usr/bin/env.
script() { { printf '#!%s\n' "$BASH" && cat; } > "$1"; }
script "$copy/count-work" <<'SH' || exit
# Runs the command and reports FAKE_INSTRUCTIONS, 1000 unless a case adds it
# to test_env. Given a list of counts and FAKE_RUNS, a file holding how many
# runs came before, each run reports the next count of the list.
report=$1
shift
"$@"
status=$?
read -ra counts <<< "${FAKE_INSTRUCTIONS:-1000}"
runs=0
if [[ -n ${FAKE_RUNS:-} ]]; then
    [[ ! -s $FAKE_RUNS ]] || read -r runs < "$FAKE_RUNS" || exit 125
    printf '%s\n' "$((runs + 1))" > "$FAKE_RUNS" || exit 125
fi
printf 'instructions\t%s\n' "${counts[runs]:?no count for run $runs}" >> "$report" || exit 125
exit "$status"
SH
script "$work/bin/fake-compiler" <<'SH' || exit
# Appends a frontend line to the work report for each count in
# FAKE_FRONTEND, then FAKE_REPORT_LINE as it is. The counts come from the
# environment so that the command, which names its row, stays the same.
for count in ${FAKE_FRONTEND:-}; do printf 'frontend\t%s\n' "$count" >> "$EXN_WORK_REPORT" || exit; done
if [[ -n ${FAKE_REPORT_LINE:-} ]]; then printf '%s\n' "$FAKE_REPORT_LINE" >> "$EXN_WORK_REPORT" || exit; fi
SH
printf 'exit 0\n' | script "$work/bin/cargo" || exit
chmod u+x "$copy/count-work" "$work/bin/fake-compiler" "$work/bin/cargo" || exit
printf 'fn main() {}\n' > "$crate/src/main.rs" || exit
printf '[package]\nname = "crate"\n' > "$crate/Cargo.toml" || exit
tab=$'\t'

# Writes the table: a row of another check, then the rows of the case check,
# each the space-separated kind and baselines and then the command, which is
# fake-compiler when the row names none.
table() {
    local row kind default safe label
    printf '# check\tkind\tdefault\tsafe\tcommand\nother\tfrontend\t1\t1\tunrelated\n' > "$budgets" || exit
    for row; do
        read -r kind default safe label <<< "$row"
        printf 'case\t%s\t%s\t%s\t%s\n' "$kind" "$default" "$safe" "${label:-fake-compiler}" >> "$budgets" || exit
    done
}

# case_check NAME STATUS PATTERN SCRIPT runs SCRIPT as the body of a check
# named case, with its own copy of the crate as $crate, and expects its exit
# STATUS and, unless PATTERN is empty, an extended regular expression its
# stderr matches.
case_check() {
    local name=$1 wanted=$2 pattern=$3 script=$4 status=0
    PATH="$work/bin:$PATH" bash -c '
        source "$1" || exit
        setup case
        cp -R "$2" "$work/crate" || exit
        crate=$work/crate
        eval "$3"
    ' case "$copy/cli-helpers.sh" "$crate" "$script" > "$work/case.out" 2> "$work/case.err" || status=$?
    [[ $status == "$wanted" ]] || { cat "$work/case.err" >&2; die "$name: expected exit $wanted, got $status"; }
    if [[ -n $pattern ]] && ! grep -Eq -- "$pattern" "$work/case.err"; then
        cat "$work/case.err" >&2
        die "$name: stderr does not match $pattern"
    fi
}

# A run of the stand-in compiler that reports the given frontend counts.
report() { printf 'test_env+=("FAKE_FRONTEND=%s"); run 0 fake-compiler\n' "$1"; }

# A failure because the commands no longer match the rows says that an edit
# to the test is the usual cause and what to do; one because of the amount
# of work says neither.
unmatched_rows='no longer match its rows of tests/work-budgets.tsv'
unmatched_header='case check failed: its commands do not match its rows of work-budgets.tsv'
expect_unmatched() {
    grep -Fq "$unmatched_rows" "$work/case.err" && grep -Fq "$unmatched_header" "$work/case.err" ||
        { cat "$work/case.err" >&2; die "$1: the failure does not say the commands no longer match the rows"; }
}
refuse_unmatched() {
    ! grep -Fq "$unmatched_rows" "$work/case.err" && ! grep -Fq 'its commands do not match' "$work/case.err" &&
        grep -Fq 'case check failed: work outside its budgets' "$work/case.err" ||
        { cat "$work/case.err" >&2; die "$1: a failure in the amount of work blames the commands"; }
}

# A check that runs nothing needs no table; one that runs a command needs it.
case_check 'nothing run' 0 '' ':'
case_check 'no table' 1 'no work budget table' 'run 0 true'
# One without rows fails and prints the rows to add, named for the check:
# the frontend's reductions, then the instructions of the command.
table
case_check 'no rows' 1 'work row 1 \(frontend\) has no baseline row' "$(report 100)"
expect_unmatched 'no rows'
grep -Fxq "case${tab}frontend${tab}100${tab}-${tab}fake-compiler" "$work/case.err" &&
    grep -Fxq "case${tab}instructions${tab}1000${tab}-${tab}fake-compiler" "$work/case.err" ||
    { cat "$work/case.err" >&2; die 'no rows: the measured rows lack the rows to add'; }
# With them comes the backstop row: ten times the longest command, at least
# two minutes.
grep -Eq "^case${tab}backstop${tab}120${tab}-${tab}ten times the longest command, [0-9]+ s: fake-compiler\$" \
    "$work/case.err" || { cat "$work/case.err" >&2; die 'no rows: the measured rows lack the backstop row'; }
# A command's row names it in printable ASCII, with long words shortened.
case_check 'command label' 1 'has no baseline row' "run 0 true \"\$(printf '%070d' 0)\" \$'\\xc3\\xa9' \"\$work/x\""
grep -Fxq "case${tab}instructions${tab}1000${tab}-${tab}true $(printf '%048d' 0)...(70 bytes) ?? WORK/x" \
    "$work/case.err" || { cat "$work/case.err" >&2; die 'command label: not the shortened ASCII label'; }
case_check 'long command label' 1 'has no baseline row' "run 0 true $(printf 'ab %.0s' {1..100})"
grep -Fxq "case${tab}instructions${tab}1000${tab}-${tab}true $(printf 'ab %.0s' {1..51})ab...(304 bytes)" \
    "$work/case.err" || { cat "$work/case.err" >&2; die 'long command label: not the shortened label'; }

# A backstop row sets the check's backstop, here 3 s for a busy loop the
# idle limit does not stop, and is not a row of measured work.
table 'backstop 3 -'
case_check 'table backstop' 0 '' \
    'test_idle_limit=2 run 124 bash -c "while :; do :; done"; grep -Fq "backstop of 3s passed" "$stderr" || die "the table backstop was not used"'

# The budget is 1.25 times the baseline, both ways, for each kind of work.
table 'frontend 100 -' 'instructions 1000 -'
case_check 'at the upper bound' 0 '' "$(report 125)"
case_check 'over the upper bound' 1 'is 126, over 1.25 times its baseline 100' "$(report 126)"
case_check 'at the lower bound' 0 '' "$(report 80)"
case_check 'under the lower bound' 1 'is 79, under its baseline 100 divided by 1.25' "$(report 79)"
case_check 'instructions at the upper bound' 0 '' "test_env+=(FAKE_INSTRUCTIONS=1250); $(report 100)"
case_check 'instructions over the upper bound' 1 'is 1251, over 1.25 times its baseline 1000' \
    "test_env+=(FAKE_INSTRUCTIONS=1251); $(report 100)"
case_check 'instructions under the lower bound' 1 'is 799, under its baseline 1000 divided by 1.25' \
    "test_env+=(FAKE_INSTRUCTIONS=799); $(report 100)"
# The compiler runs of one command add up.
case_check 'summed runs' 0 '' "$(report '60 40')"
# A report line of any other shape fails, the old one with a preference too.
case_check 'malformed report line' 1 'malformed work report line: frontend default 60' \
    "test_env+=(\"FAKE_REPORT_LINE=frontend${tab}default${tab}60\"); run 0 fake-compiler"
# A command that is stopped reports no instructions and has no row.
case_check 'stopped command' 0 '' "test_idle_limit=2 run 124 sleep 30; $(report 100)"

# A command run in an odd number of processes (work_processes) records the
# median of their instructions, so one outlier does not decide its row,
# and prints every count.
table 'instructions 1000 - true'
processes() { printf 'test_env+=("FAKE_INSTRUCTIONS=%s" "FAKE_RUNS=$work/runs"); work_processes=%s run 0 %s\n' "$1" "$2" "$3"; }
case_check 'median of processes' 0 '' "$(processes '1000 9000 1100' 3 true)"
grep -Fq 'work of 3 processes: instructions 1000 9000 1100, median 1100: true' "$work/case.err" ||
    { cat "$work/case.err" >&2; die 'median of processes: the counts are not printed'; }
case_check 'median over its bound' 1 'is 1300, over 1.25 times its baseline 1000' \
    "$(processes '9000 1000 1300' 3 true)"
refuse_unmatched 'median over its bound'
case_check 'one process' 0 '' "$(processes 1250 1 true)"
case_check 'even processes' 1 'work_processes must be an odd count of processes, not 2' \
    "$(processes '1000 1000' 2 true)"
# Every process must print what the first did; print-runs prints how many
# runs came before it.
script "$work/bin/print-runs" <<'SH' || exit
[[ ! -s ${FAKE_RUNS:-} ]] || cat "$FAKE_RUNS"
SH
chmod u+x "$work/bin/print-runs" || exit
table 'instructions 1000 - print-runs'
case_check 'processes that differ' 1 'process 2 of 3 printed other output than the first' \
    "$(processes '1000 1000 1000' 3 print-runs)"
# Their only work is instructions: a compiler's reductions are not taken
# from a median.
table 'frontend 100 -' 'instructions 1000 -'
case_check 'frontend work in processes' 1 'reports its instructions alone, once: frontend 100' \
    'test_env+=(FAKE_FRONTEND=100); work_processes=3 run 0 fake-compiler'

# A row's baseline belongs to its command: another command, or another kind
# of work, in its place fails, and the printed rows keep none of its
# baselines.
case_check 'another command' 1 'work row 1 \(frontend\) has another command or kind than its baseline row \(frontend\):' \
    'test_env+=(FAKE_FRONTEND=100); run 0 fake-compiler --other'
grep -Fxq '    measured: fake-compiler --other' "$work/case.err" && grep -Fxq '    baseline: fake-compiler' "$work/case.err" ||
    { cat "$work/case.err" >&2; die 'another command: the failure does not show both commands'; }
expect_unmatched 'another command'
grep -Fxq "case${tab}frontend${tab}100${tab}-${tab}fake-compiler --other" "$work/case.err" ||
    { cat "$work/case.err" >&2; die 'another command: the printed row is not the measured one'; }
table 'instructions 1000 -' 'frontend 100 -'
case_check 'another kind' 1 'work row 1 \(frontend\) has another command or kind than its baseline row \(instructions\)' \
    "$(report 100)"
expect_unmatched 'another kind'

# A check of the configuration whose compiler prefers the safe side of every
# pair has its own column, here measuring work the default column would
# fail, and a failure keeps the other column's baselines.
table 'frontend 100 50' 'instructions 1000 1000'
printf 'safe\n' > "$copy/work-configuration" || exit
case_check 'safe column' 0 '' "$(report 50)"
case_check 'safe column over its bound' 1 'work row 1 \(frontend, safe\) is 100, over 1.25 times its baseline 50' \
    "$(report 100)"
refuse_unmatched 'safe column over its bound'
table 'frontend 100 -' 'instructions 1000 -'
case_check 'no safe baseline' 1 'has no safe baseline' "$(report 101)"
grep -Fxq "case${tab}frontend${tab}100${tab}101${tab}fake-compiler" "$work/case.err" ||
    { cat "$work/case.err" >&2; die 'no safe baseline: the measured rows lost the default baseline'; }
printf 'unsafe\n' > "$copy/work-configuration" || exit
case_check 'unknown configuration' 1 'unknown work budget configuration unsafe' ':'
mv "$copy/work-configuration" "$work/work-configuration.away" || exit
# Without the file, as outside Nix, the default column holds the baselines.
table 'frontend 100 50' 'instructions 1000 1000'
case_check 'default column' 1 'work row 1 \(frontend, default\) is 50, under its baseline 100 divided by 1.25' \
    "$(report 50)"

# Rows are compared in order, and a missing or extra row fails.
table 'frontend 100 -' 'instructions 1000 -' 'frontend 200 -' 'instructions 1000 -'
case_check 'missing rows' 1 'work row 3 \(frontend\) was not measured: fake-compiler$' "$(report 100)"
expect_unmatched 'missing rows'
case_check 'all rows' 0 '' "$(report 100); $(report 200)"
table 'frontend 100 -' 'instructions 1000 -'
case_check 'extra rows' 1 'work row 3 \(frontend\) has no baseline row' "$(report 100); $(report 100)"
expect_unmatched 'extra rows'

# A cargo build records its instructions and the bytes of the Rust it
# compiles, 13 here.
table 'frontend 100 -' 'instructions 1000 -' \
    'instructions 1000 - cargo build --manifest-path WORK/crate/Cargo.toml' \
    'rust-bytes 13 - cargo build --manifest-path WORK/crate/Cargo.toml'
case_check 'rust bytes' 0 '' "$(report 100); run 0 cargo build --manifest-path \"\$crate/Cargo.toml\""
table 'frontend 100 -' 'instructions 1000 -' 'instructions 1000 - cargo build --release' \
    'rust-bytes 13 - cargo build --release'
case_check 'rust bytes from the current directory' 0 '' \
    "$(report 100); (cd \"\$crate\" && run 0 cargo build --release)"
table 'frontend 100 -' 'instructions 1000 -' \
    'instructions 1000 - cargo build --manifest-path WORK/crate/Cargo.toml' \
    'rust-bytes 10 - cargo build --manifest-path WORK/crate/Cargo.toml'
case_check 'too much rust' 1 'is 13, over 1.25 times its baseline 10' \
    "$(report 100); run 0 cargo build --manifest-path \"\$crate/Cargo.toml\""
refuse_unmatched 'too much rust'

# A check that fails for its own reason reports that, not its budgets.
case_check 'failing check' 1 'case check failed: its own reason' "$(report 999); die 'its own reason'"
if grep -Fq 'outside its budgets' "$work/case.err"; then
    die 'failing check: a failed check also reported its work budgets'
fi
# Budgets are checked at exit, so replacing the EXIT trap would skip them.
case_check 'replaced exit trap' 1 'the EXIT trap no longer checks work budgets' \
    "trap 'rm -rf -- \"\$work\"' EXIT; $(report 100)"
# test_timeout limited healthy work by wall time and is retired.
case_check 'retired deadline' 1 'test_timeout is retired' 'test_timeout=30s run 0 true'
# Retain both prior inodes across a background run. The parent must
# see the new output after wait, and the old data must still be intact.
table 'instructions 1000 - true' 'instructions 1000 - echo next'
case_check 'fresh captures' 0 '' '
    run 0 true
    printf "prior stdout\n" >"$stdout"
    printf "prior stderr\n" >"$stderr"
    ln "$stdout" prior.out && ln "$stderr" prior.err || exit
    run 0 echo next &
    wait "$!" || exit
    [[ ! $stdout -ef prior.out && ! $stderr -ef prior.err &&
       $(<"$stdout") == next && ! -s $stderr &&
       $(<prior.out) == "prior stdout" && $(<prior.err) == "prior stderr" ]] ||
        die "background command did not publish fresh captures"
'
# Nix may retain a failed build after the check has cleaned its work
# directory. Keep both inode numbers in the log for storage triage.
case_check 'capture identities' 1 'expected exit 0, got 1 from false' 'run 0 false'
for stream in stdout stderr; do
    grep -Eq "capture .+/$stream inode=[0-9]+ bytes=0$" "$work/case.err" ||
        { cat "$work/case.err" >&2; die "missing $stream capture identity"; }
done
# Without its instruction counter, run refuses to run anything.
mv "$copy/count-work" "$copy/count-work.away" || exit
case_check 'no counter' 1 'the instruction counter .* is missing' 'run 0 true'
printf 'work budget controls passed\n'
