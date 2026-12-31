#!/usr/bin/env bash
# Only the comparison host sees the oracle. One catalog entry covers
# the same fixture on both systems and every profile and worker count.
set -euo pipefail
export LC_ALL=C
catalog=$1
pending=$2
linux=$3
mac=$4

compare_platform() {
    local platform=$1 report=$2 name reference extra profile workers file
    local -A seen=()
    printf '%s\n' "$platform" | cmp - "$report/platform" || {
        echo "Unexpected application platform for $platform" >&2
        return 1
    }
    while IFS=$'\t' read -r name reference extra; do
        [[ $name =~ ^[a-z0-9-]+$ && -n $reference ]] || return 1
        [[ ! -v seen[$name] ]] || return 1
        seen[$name]=1
        if [[ $reference == '!' ]]; then
            if [[ $extra != *[![:space:]]* || $extra == *$'\t'* ]]; then
                echo "Missing or invalid exclusion reason for $name" >&2
                return 1
            fi
            printf '%s\t%s\texcluded\n' "$platform" "$name" >> application-gaps || return 1
            printf '%s\t%s\t-\t-\texcluded\t%s\n' "$platform" "$name" "$extra"
            continue
        fi
        [[ -z $extra ]] || return 1
        if [[ $reference == - ]]; then
            printf '%s\t%s\n' "$platform" "$name" >> application-gaps || return 1
            printf '%s\t%s\t-\t-\tpending\n' "$platform" "$name"
            continue
        fi
        for profile in debug release; do
            for workers in 1 4; do
                file="$report/$name-$profile-$workers"
                if [[ ! -s $reference || ! -s $file ]]; then
                    echo "Missing application evidence for $platform $name $profile $workers" >&2
                    return 1
                fi
                diff -u "$reference" "$file" >&2 || {
                    echo "Different application output for $platform $name $profile $workers" >&2
                    return 1
                }
                printf '%s\t%s\t%s\t%s\tverified\n' "$platform" "$name" "$profile" "$workers"
            done
        done
    done < "$catalog" || return 1
}

compare() {
    : > application-gaps || return 1
    compare_platform linux-arm64 "$1" || return 1
    compare_platform macos-arm64 "$2" || return 1
    sort application-gaps | diff -u "$pending" - >&2 || {
        echo 'ARM64 application coverage changed' >&2
        return 1
    }
}

expect_rejection() {
    local reason=$1
    shift
    if compare "$@" > rejected-applications.tsv 2> rejected-applications.log; then
        echo "Accepted invalid application evidence from $catalog" >&2
        exit 1
    fi
    grep -Fq "$reason" rejected-applications.log || { cat rejected-applications.log >&2; exit 1; }
}

compare "$linux" "$mac"
{ cat "$catalog"; printf 'unexplained\t!\t  \n'; } > missing-reason
catalog=missing-reason expect_rejection 'Missing or invalid exclusion reason for unexplained' "$linux" "$mac"
# An exclusion with a reason still needs a corresponding registry entry.
awk -F '\t' 'BEGIN { OFS="\t" }
    $1 == "project-source" { $2 = "!"; $3 = "Test exclusion with a reason" }
    { print }' "$catalog" > reclassified-applications
catalog=reclassified-applications expect_rejection 'application coverage changed' "$linux" "$mac"
expect_rejection 'Unexpected application platform for linux-arm64' "$mac" "$linux"
expect_rejection 'Unexpected application platform for macos-arm64' "$linux" "$linux"
{ cat "$catalog"; printf 'unmeasured\t-\n'; } > extended-applications
catalog=extended-applications expect_rejection 'application coverage changed' "$linux" "$mac"
{ cat "$pending"; printf 'macos-arm64\tcallback-traces\n'; } | sort > stale-applications
pending=stale-applications expect_rejection 'application coverage changed' "$linux" "$mac"

# Corrupt only the final run. Checking the first result or comparing
# two profiles of the same compiler cannot establish agreement with OTP.
awk '$1 == "callback-traces" && $2 != "-"' "$catalog" > callback-catalog
test "$(wc -l < callback-catalog)" = 1
catalog=callback-catalog
pending=/dev/null
mkdir application-control
for file in platform callback-traces-debug-1 callback-traces-debug-4 callback-traces-release-1; do
    ln -s "$mac/$file" "application-control/$file"
done
expect_rejection 'Missing application evidence for macos-arm64 callback-traces release 4' "$linux" application-control
sed '1d' "$mac/callback-traces-release-4" > application-control/callback-traces-release-4
expect_rejection 'Different application output for macos-arm64 callback-traces release 4' "$linux" application-control
