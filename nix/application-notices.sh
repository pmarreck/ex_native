#!/usr/bin/env bash
set -uo pipefail

die() {
    printf 'Application notices: %s\n' "$*" >&2
    exit 1
}

output=$1
platform=$2
shift 2
work=$(mktemp -d -t exnative-notices-XXXXXXXX) || exit
trap 'rm -rf -- "$work"' EXIT
export LC_ALL=C CARGO_HOME="$work/cargo"
declare -A package_records
for vendor in "$@"; do
    find -L "$vendor" -mindepth 2 -maxdepth 2 -name Cargo.toml -type f -print0 |
        sort -z >"$work/manifests" || exit
    while IFS= read -r -d '' manifest; do
        root=${manifest%/*}
        package=$(cargo metadata --manifest-path "$manifest" --offline --no-deps --format-version 1 |
            jq -ce '.packages | if length == 1 then .[0] else error("expected one Cargo package") end') || exit
        name=$(jq -er '.name + "-" + .version' <<<"$package") || exit
        license=$(jq -c '.license' <<<"$package") || exit
        declared=$(jq -r '.license_file // empty' <<<"$package") || exit

        find -L "$root" -mindepth 1 -maxdepth 1 -type f \( -iname 'license*' -o -iname 'licence*' \
            -o -iname 'copyright*' -o -iname 'copying*' -o -iname 'notice*' -o -iname 'unlicense*' \) \
            -printf '%f\0' >"$work/files" || exit
        # r-efi includes its license text and attributions in AUTHORS.
        if [[ $name == r-efi-7.2.0 ]]; then
            grep -Fxq 'AUTHORS-MIT:' "$root/AUTHORS" || die "$name lacks its MIT notice"
            printf 'AUTHORS\0' >>"$work/files" || exit
        fi
        if [[ -n $declared ]]; then
            if [[ $declared != /* ]]; then declared=$root/$declared; fi
            actual=$(realpath -e "$declared") || die "$name has a missing license file"
            actual_root=$(realpath -e "$root") || exit
            [[ -f $actual && $actual == "$actual_root/"* ]] || die "$name declares a license outside its package"
            relative=$(realpath -s --relative-to="$root" "$declared") || exit
            printf '%s\0' "$relative" >>"$work/files" || exit
        fi
        sort -zu "$work/files" >"$work/ordered" || exit
        mapfile -d '' -t notices <"$work/ordered"
        (( ${#notices[@]} > 0 )) || die "$name has no bundled license notice"

        for relative in "${notices[@]}"; do
            notice=$root/$relative
            target=$output/cargo/$name/$relative
            grep -aq '[^[:space:]]' "$notice" || die "$name has an empty license notice"
            if [[ -e $target ]]; then
                cmp -s "$notice" "$target" || die "$name has conflicting license notices"
            else
                install -Dm644 "$notice" "$target" || exit
            fi
        done

        files=$(printf '%s\n' "${notices[@]}" | jq -Rsc 'split("\n")[:-1]') || exit
        record=$(jq -nc --arg key "$name" --argjson license "$license" --argjson notice_files "$files" \
            '{key: $key, value: {$license, $notice_files}}') || exit
        if [[ -v package_records[$name] && ${package_records[$name]} != "$record" ]]; then
            die "$name has conflicting license metadata"
        fi
        package_records[$name]=$record
    done <"$work/manifests"
done
(( ${#package_records[@]} > 0 )) || die 'no Cargo packages found'
printf '%s\n' "${package_records[@]}" |
    jq -sS --arg scope "${NOTICE_SCOPE:-License notices for the $platform application profiles}" '
    {cargo_packages: from_entries, project: {license: "MIT", notice_file: "exnative/LICENSE"},
     $scope}
' >"$output/manifest.json" || exit

cd -- "$output" || exit
find . -type f -printf '%P\0' | sort -z >"$work/bundle-files" || exit
while IFS= read -r -d '' file; do
    grep -aq '[^[:space:]]' "$file" || die "empty notice or manifest file $file"
    sha256sum -- "$file" || exit
done <"$work/bundle-files" >SHA256SUMS
