#!/usr/bin/env bash
set -uo pipefail
aggregate=$1
measure=$2
work=$PWD/project-artifacts-fixture
parts=()
mkdir "$work" || exit
for name in alpha beta; do
    part="$work/test-hash-exnative-project-loading-$name"
    parts+=("$part")
    for program in {1..10}; do
        directory=$part/programs/$program
        mkdir -p "$directory" || exit
        printf '{"entry":"%s.%s","original":{},"original_macro_expansions":{},"unmeasured_macro_functions":[]}\n' \
            "$name" "$program" > "$directory/reachability.json" || exit
        printf '%s.%s\n' "$name" "$program" >> "$work/expected-entries" || exit
    done
    printf 'compared output from %s\n' "$name" > "$part/1.native.out" || exit
done

# The fixture with a deliberately injected stock macro is required.
# No other project gets an exception, even with the same program name.
stock=$work/test-hash-exnative-project-loading-supervised-otp
control=$stock/programs/supervised-macro-control
mkdir -p "$control" || exit
cat >"$control/reachability.json" <<'JSON'
{"entry":"NativeOtpFixture.main/0","original":{},"original_macro_expansions":{"ExNative.RuntimeConfig.script/0":{"Kernel.if/2":1}},"unmeasured_macro_functions":[]}
JSON
bash "$aggregate" "$work/out" "$measure" "${parts[@]}" "$stock" || exit
cmp "$control/reachability.json" "$work/out/original-code/stock-control.json" || exit
cmp "${parts[0]}/1.native.out" "$work/out/native-output/alpha/1.native.out" || exit
cmp "${parts[1]}/1.native.out" "$work/out/native-output/beta/1.native.out" || exit
jq -e '.programs == 20' "$work/out/original-code/summary.json" > /dev/null || exit
jq -r '.entry' "$work/out/original-code/programs.jsonl" | LC_ALL=C sort > "$work/observed-entries" || exit
LC_ALL=C sort "$work/expected-entries" | cmp - "$work/observed-entries" || exit

expect_failure() {
    local test=$1 message=$2
    shift 2
    if "$@" >"$work/$test.log" 2>&1; then
        printf 'accepted %s\n' "$test" >&2
        exit 1
    fi
    grep -Fq "$message" "$work/$test.log" || { cat "$work/$test.log" >&2; exit 1; }
}

expect_failure missing 'missing stock macro control' bash "$aggregate" "$work/missing" "$measure" "${parts[@]}"
expect_failure duplicate 'duplicate stock macro control' bash "$aggregate" "$work/duplicate" "$measure" "${parts[@]}" "$stock" "$stock"
cp -R "$control" "${parts[0]}/programs/" || exit
expect_failure namesake 'supervised-macro-control' bash "$aggregate" "$work/namesake" "$measure" "${parts[@]}" "$stock"
sample=0
for defect in 'del(.original)' '.unmeasured_macro_functions=["Foo.bar/0"]' \
    '.original_macro_expansions["ExNative.RuntimeConfig.script/0"]["Kernel.if/2"]=2' \
    '.original_macro_expansions={}' '.entry="Other.main/0"'; do
    jq "$defect" "$work/out/original-code/stock-control.json" >"$control/reachability.json" || exit
    sample=$((sample + 1))
    expect_failure "invalid-$sample" 'unexpected stock macro control' bash "$aggregate" "$work/invalid-$sample" "$measure" "${parts[@]}" "$stock"
done

clean=${parts[0]}/programs/1/reachability.json
bad=$work/negative
mkdir "$bad" || exit
reject_report() {
    jq "$1" "$clean" >"$bad/reachability.json" || exit
    sample=$((sample + 1))
    expect_failure "report-$sample" "$2" bash "$measure" "$work/result-$sample" "$bad"
}
for source in library:Enum adapted:Kernel injected:Kernel future:Unknown; do
    reject_report ".original={\"$source\":[\"Control.f/1\"]}" "$source: 1 in 1 programs"
done
reject_report '.original_macro_expansions={"Control.f/1":{"Kernel.if/2":1}}' '1 observed'
reject_report '.unmeasured_macro_functions=["Control.f/1"]' '1 functions lack an expansion trace'
for defect in 'del(.original)' 'del(.original_macro_expansions)' 'del(.unmeasured_macro_functions)' \
    '.original={"library:Enum":null}' '.original_macro_expansions={"Sample.f/1":{"Kernel.if/2":-1}}' \
    '.original_macro_expansions={"Sample.f/1":{}}' '.unmeasured_macro_functions={}' '., .'; do
    reject_report "$defect" 'missing or malformed original-code evidence'
done
printf 'Project outputs, reachability reports and the stock control were verified\n'
