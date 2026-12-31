#!/usr/bin/env bash
# Both compilers must run every child provider. The ordinary project diff
# compares the complete returned maps and exception text separately.
set -euo pipefail
export LC_ALL=C
macros=$1
catalog=$2
outputs=$3
awk '/^defmodule / { module = $2 }
     /^[[:space:]]*def child_spec\(/ { print module }' "$macros"/*.ex |
    sort > child-providers
test -s child-providers
awk '/^#/ || !NF { next }
     NF < 2 || seen[$1]++ { exit 1 }
     { print $1 }' "$catalog" > documented-providers
diff -u documented-providers child-providers
while read -r provider; do
    for action in plain one two computed-one computed-two rejected; do
        echo "$provider $action"
    done
done < child-providers | sort > expected-actions
for mode in native actor; do
    file="$outputs/child-specifications-$mode.out"
    test -s "$file"
    sed -n 's/^child provider: //p' "$file" | sort | diff -u expected-actions -
done
