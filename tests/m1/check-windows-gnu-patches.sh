#!/usr/bin/env bash
set -euo pipefail

out=${1:?source bundle directory}
recipe=${2:?pinned producer recipe directory}
manifest="$out/provenance.json"
build_info="$out/evidence/upstream-build-info.txt"
export LC_ALL=C

# The embedded supplier log is independent of the pinned recipe tree.
jq -ce '.sources | to_entries[] | .value + {component: .key}' "$manifest" > source-records
printf 'component\tposition\tstrip\tpatch_sha256\tproducer_patch\n' > "$out/evidence/patch-associations.tsv"

while IFS= read -r source; do
    component=$(jq -er .component <<<"$source")
    archive=$(jq -er .archive <<<"$source")
    record_name=$(jq -er .record <<<"$source")
    recipe_script=$(jq -er .script <<<"$source")
    expected_version=$(jq -r '.version // empty' <<<"$source")
    expected_url=$(jq -r '.reportedUrl // empty' <<<"$source")
    prefix="$recipe/scripts/$recipe_script"

    while IFS= read -r unpatched; do
        awk -v name="$unpatched" '
            $1 == "name" { active = ($3 == name) }
            active && $1 == "patches" { count++; if (NF != 2) invalid = 1 }
            END { if (count != 1 || invalid) exit 1 }
        ' "$build_info"
    done < <(jq -r '.recordsWithoutPatches[]?' <<<"$source")

    awk -v name="$record_name" '
        $1 == "name" { active = ($3 == name); if (active) count++ }
        active && ($1 == "version" || $1 == "url" || $1 == "patches" || $1 == "configuration:") {
            value = $0
            sub(/^[^:]*:[[:blank:]]*/, "", value)
            sub(/[[:blank:]]*$/, "", value)
            print $1 "\t" value
        }
        END { if (count != 1) exit 1 }
    ' "$build_info" > "$component.record"

    if [[ -n $expected_version ]]; then
        grep -Fxq $'version\t'"$expected_version" "$component.record"
        grep -Fxq $'url\t'"$expected_url" "$component.record"
    fi
    grep -Fq $'configuration:\t' "$component.record"
    patches=$(awk -F '\t' '$1 == "patches" {print $2}' "$component.record")
    test "$(grep -c '^patches' "$component.record")" = 1
    [[ -n $patches ]] || continue

    tree=$(mktemp -d)
    tar -xf "$out/sources/$archive" --strip-components=1 -C "$tree"
    # The producer tries strip levels 0 through 3 and keeps the first match.
    IFS=, read -r -a ordered <<<"$patches"
    for index in "${!ordered[@]}"; do
        patch_name=${ordered[index]# }
        [[ $patch_name == "$component/"* && $patch_name != *..* ]]
        grep -Fq "$patch_name" "$prefix"
        patch_path="$recipe/patches/$patch_name"
        install -Dm644 "$patch_path" "$out/patches/$patch_name"
        matched=
        for strip in 0 1 2 3; do
            if patch -d "$tree" --batch --forward --dry-run -p"$strip" -i "$patch_path" > patch.log 2>&1; then
                matched=$strip
                break
            fi
        done
        if [[ -z $matched ]]; then
            printf 'Producer patch does not apply to pinned %s source: %s\n' "$component" "$patch_name" >&2
            cat patch.log >&2
            exit 1
        fi
        patch -d "$tree" --batch --forward -p"$matched" -i "$patch_path" >> patch.log
        checksum=$(sha256sum -- "$patch_path")
        printf '%s\t%d\t%s\t%s\t%s\n' "$component" "$((index + 1))" "$matched" "${checksum%% *}" "$patch_name" \
            >> "$out/evidence/patch-associations.tsv"
    done
done < source-records
