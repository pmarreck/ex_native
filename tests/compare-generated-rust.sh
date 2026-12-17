#!/usr/bin/env bash
# Compare generated Rust in two complete x86_64-linux flake snapshots.
# Usage: bash tests/compare-generated-rust.sh BEFORE AFTER NEW_REPORT_DIR
# BEFORE and AFTER are flake references without a fragment. Use immutable
# revisions or clean path: snapshots. The report preserves the inventories.
set -euo pipefail
export LC_ALL=C
umask 077
[[ $# == 3 ]] || { echo "usage: $0 BEFORE AFTER NEW_REPORT_DIR" >&2; exit 2; }
mkdir "$3"
report=$(realpath "$3")

inventory() {
  local ref=$1 side=$2 mode
  local -a roots
  mkdir "$report/$side"
  nix eval --json "$ref#checks.x86_64-linux" --apply 'c: builtins.mapAttrs (_: d: d.drvPath) c' >"$report/$side/targets.json"
  (
    cd "$report/$side"
    jq -r 'to_entries[] | [.key,.value] | @tsv' <targets.json >checks.tsv
    cut -f1 checks.tsv | sort >checks
    for mode in default safe; do
      awk -v mode="$mode" '($1 ~ /^preferSafe-/)==(mode=="safe") {print $2}' checks.tsv >"$mode.roots"
      mapfile -t roots <"$mode.roots"
      (( ${#roots[@]} > 0 ))
      nix-store --query --requisites "${roots[@]}" >"$mode.closure"
      grep -E -- '-exnative-generated-.+\.drv$' "$mode.closure" | sort -u >"$mode.programs"
    done
    # Default checks can depend on the safe build too. Count shared
    # derivations only once and classify those by safe reachability.
    sort -u default.programs safe.programs >programs
    xargs -n 128 nix derivation show <programs | jq -r '
      (.derivations // .) | to_entries[] | .value as $v |
      ($v.env.disallowedReferences |
        if endswith("-compiled-frontend") then "reference"
        elif test("-exnative-[0-9]+[.][0-9]+[.][0-9]+$") then "independent"
        else error("unknown compiler: " + .) end) as $provider |
      [(.key | split("/") | last), ($v.outputs.out.path | split("/") | last),
       $provider, ($v.env.EXN_CORE_MATH_SOURCE // "-"), $v.name, $v.env.buildCommand] | @tsv
    ' >descriptions
    # Some programs have the same name but different entry points,
    # compiler providers, targets or math sources. Reject ambiguous pairs.
    awk -F '\t' '
      FNR==NR {sub(/^.*\//, ""); safe[$0]=1; next}
      NF!=6 || $6 !~ /emit-rust/ {exit 1}
      {print (($1 in safe)?"safe":"default") "\t" $3 "\t" $4 "\t" $5 "\t" $6 "\t/nix/store/" $2}
    ' safe.programs descriptions | sort >named
    cut -f1-5 named >keys
    uniq -d keys >duplicates
    if [[ -s duplicates || $(wc -l <keys) != "$(wc -l <programs)" ]]; then
      echo "missing or ambiguous program identity in $side" >&2
      exit 1
    fi
    cut -f6 named >outputs
  )
}

build_sources() {
  local -a programs
  (
    cd "$report/$1"
    mapfile -t programs <programs
    nix build --no-link --print-out-paths --max-jobs 2 --cores 2 --keep-going \
      "${programs[@]/%/^out}" | sort -u >built
    sort -u outputs >expected
    diff -u expected built
  )
}

rust_files() {
  (
    cd "$1"
    test -s src/main.rs
    find -L . -type f -name '*.rs' -print0 | sort -z
  )
}

inventory "$1" before
inventory "$2" after
cd "$report"
diff -u before/checks after/checks
diff -u before/keys after/keys
build_sources before
build_sources after
paste before/outputs after/outputs >pairs
while IFS=$'\t' read -r left right; do
  rust_files "$left" >before/files
  rust_files "$right" >after/files
  cmp before/files after/files || { echo "file set differs: $left $right" >&2; exit 1; }
  while IFS= read -r -d '' file; do
    cmp "$left/$file" "$right/$file"
  done <before/files
done <pairs
echo "Identical Rust in $(wc -l <pairs) generated trees across $(wc -l <before/checks) checks."
