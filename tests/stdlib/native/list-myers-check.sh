#!/usr/bin/env bash
set -euo pipefail

source_file=$1
native=$2
inputs=()
for ((length=0; length<=6; length++)); do
    for ((word=0; word<1<<length; word++)); do
        text=
        for ((position=0; position<length; position++)); do
            text+=$(((word>>position)&1))
        done
        inputs+=("$text")
    done
done

elixir -r "$source_file" -e 'ListMyersContract.main()' -- "${inputs[@]}" > list-myers-beam.out
"$native" "${inputs[@]}" > list-myers-native.out
diff -u list-myers-beam.out list-myers-native.out
printf 'native List.myers_difference/2 matches BEAM on %d input pairs and the boundary cases\n' \
    "$((${#inputs[@]} * ${#inputs[@]}))"
