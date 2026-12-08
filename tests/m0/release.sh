#!/usr/bin/env bash
set -uo pipefail

check_matrix() {
    local root=$1 require_verified=$2
    awk -F '|' -v require_verified="$require_verified" '
        function trim(value) {
            sub(/^[ \t]+/, "", value)
            sub(/[ \t]+$/, "", value)
            return value
        }
        /^\|[ \t]*[RG][0-9][0-9]([ \t]|\|)/ {
            identifier = $0
            sub(/^\|[ \t]*/, "", identifier)
            identifier = substr(identifier, 1, 3)
            if (FILENAME == ARGV[1]) {
                declared[identifier]++
                spec_rows++
            } else {
                listed[identifier]++
                status = trim($3)
                if (trim($2) == identifier && NF >= 4 && status ~ /^(planned|implemented|verified)$/)
                    statuses[identifier] = status
                compatibility_rows++
            }
        }
        END {
            invalid = spec_rows != 24 || compatibility_rows != 24
            for (type = 1; type <= 2; type++) {
                prefix = type == 1 ? "G" : "R"
                first = type == 1 ? 0 : 1
                for (row = first; row < first + 12; row++) {
                    id = sprintf("%s%02d", prefix, row)
                    if (declared[id] != 1 || listed[id] != 1 || !(id in statuses))
                        invalid = 1
                    if (statuses[id] != "verified")
                        incomplete = incomplete (incomplete == "" ? "" : ", ") id
                }
            }
            if (invalid) {
                print "Version-1 matrix must have one valid status per specification ID" > "/dev/stderr"
                exit 2
            }
            if (require_verified == "yes" && incomplete != "") {
                print "Version 1 is incomplete. Unverified rows: " incomplete > "/dev/stderr"
                exit 1
            }
        }
    ' "$root/docs/ExNative-SPEC.md" "$root/docs/compatibility.md"
}

check_source_license() {
    local license=$1 manifest=$2 notices=$3 first_line
    IFS= read -r first_line <"$license" || return 1
    if [[ $first_line != 'MIT License' ]] ||
        ! awk '/^\[/ { package = ($0 == "[package]") } package && /^license = "MIT"$/ { found = 1 } END { exit !found }' "$manifest"; then
        printf "ExNative's source license and Cargo metadata must identify MIT\n" >&2
        return 1
    fi
    if ! jq -e '.project == {"license":"MIT", "notice_file":"exnative/LICENSE"}' \
        "$notices/manifest.json" >/dev/null ||
        ! cmp -s "$license" "$notices/exnative/LICENSE"; then
        printf 'The application notices must contain the ExNative source license\n' >&2
        return 1
    fi
}

# OTP's float formatting, which programs link: d2s.c (Apache-2.0 OR BSL-1.0)
# and the to_chars.h it includes (Apache-2.0 WITH LLVM-exception AND
# BSL-1.0, recorded in OTP's vendor.info) need all three texts.
check_float_notices() {
    local notices=$1/otp-ryu file
    for file in LICENSE-Boost LICENSE-Apache2 LICENSE-LLVM-exception vendor.info; do
        if [[ ! -s $notices/$file ]]; then
            printf 'The application notices lack otp-ryu/%s\n' "$file" >&2
            return 1
        fi
    done
    if ! grep -q 'LLVM Exceptions to the Apache 2.0 License' "$notices/LICENSE-LLVM-exception" ||
        ! grep -v '^//' "$notices/vendor.info" | jq -e 'any(.[]; .ID == "ryu-to_chars" and .licenseDeclared == "Apache-2.0 WITH LLVM-exception AND BSL-1.0")' \
            >/dev/null; then
        printf "The application notices must carry to_chars.h's license as OTP records it\n" >&2
        return 1
    fi
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
    check_source_license "$2" "$3" "$4" || exit
    check_float_notices "$4" || exit
    check_matrix "$1" yes
fi
