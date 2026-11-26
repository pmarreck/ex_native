#!/usr/bin/env bash
set -euo pipefail

rust=${1:?Windows Rust payload}
archive=${2:?supplier MinGW archive}
out=${3:?evidence directory}
extractor=${4:-7zz}
target=lib/rustlib/x86_64-pc-windows-gnu
export LC_ALL=C
mkdir -p "$out" upstream
(
    cd "$rust"
    find bin "$target/bin" "$target/lib/self-contained" -maxdepth 1 -type f \
        \( -name 'libgcc_s_*.dll' -o -name 'libwinpthread-1.dll' -o -name '*.a' -o -name '*.o' \)
    find "$target/bin/self-contained" -maxdepth 1 -type f \
        \( -name '*.exe' -o -name '*.dll' \)
) | sort -u > shipped
test -s shipped

# Extract every producer file that has a staged GNU file's basename.
awk -F / '{print $NF}' shipped | sort -u > shipped-names
"$extractor" l -slt "$archive" |
    awk -F ' = ' '/^Path = mingw64\// {print $2}' |
    awk -F / 'NR == FNR {name[$0] = 1; next} name[$NF]' shipped-names - |
    sort -u > original-files
test -s original-files
"$extractor" x -y "-o$PWD/upstream" "$archive" @original-files >/dev/null
"$extractor" x -so "$archive" mingw64/build-info.txt | tr -d '\r' > "$out/upstream-build-info.txt"

printf 'rust_payload_path\tsha256\tproducer_archive_path\n' > "$out/binary-origins.tsv"
while IFS= read -r path; do
    matched=
    while IFS= read -r original; do
        [[ ${original##*/} == "${path##*/}" ]] || continue
        if cmp -s "$rust/$path" "upstream/$original"; then
            matched=$original
            break
        fi
    done < original-files
    if [[ -z $matched ]]; then
        printf 'No byte-identical producer file for %s\n' "$path" >&2
        exit 1
    fi
    checksum=$(sha256sum -- "$rust/$path")
    printf '%s\t%s\t%s\n' "$path" "${checksum%% *}" "$matched" >> "$out/binary-origins.tsv"
done < shipped
