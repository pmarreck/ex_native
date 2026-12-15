#!/usr/bin/env bash
# Checks that source adapted from upstream code keeps the upstream's license
# notices, as tests/notices/adapted.txt lists it, and that code named after
# the upstream functions it follows is in the code that list marks.
#
# Usage: check.sh SOURCE ELIXIR_SRC OTP_SRC
# SOURCE holds tests/notices/adapted.txt and the sources it scans: the Rust
# of crates/exnative-syntax/src, crates/exnative-syntax-tools/src (the
# programs that check the parser), crates/exnative-lalr/src,
# crates/exnative-expander/src, crates/exnative-eval/src and
# crates/exnative-expander-tools/src, and the Elixir scripts of frontend; ELIXIR_SRC and OTP_SRC are the pinned upstream source
# trees. Notice lines are // comments in Rust and # comments in Elixir.
#
# It fails when
# - a listed file does not open with a block of SPDX lines that holds the
#   notice lines of each of its upstream files, or a listed snippet does not
#   open with its upstream's;
# - an upstream file's notice has no license line, or no copyright line
#   although the file has SPDX lines of its own or a copyright-like line;
# - a listed snippet function is outside its snippet;
# - a function in the parser or its tools (crates/exnative-syntax/src,
#   crates/exnative-syntax-tools/src) has the name of a function in
#   the Erlang code of Elixir's grammar, outside the files listed as adapted
#   from that grammar;
# - a function in a scanned crate is named, or a doc comment cites in
#   backquotes, a function of OTP's yecc.erl, outside code listed as adapted
#   from yecc.erl (only names with an underscore: yecc also has short
#   generic names, such as line and tokens, that ExNative's code uses for its
#   own purposes);
# - a Rust file in a scanned crate holds a phrase of the messages of Elixir's
#   tokenizer (a run of at least 32 characters and five spaces in a string
#   literal of elixir_tokenizer.erl, elixir_interpolation.erl or
#   unicode/tokenizer.ex) and is not listed as adapted from that file;
# - a Rust file in a scanned crate, or an Elixir script of the frontend,
#   declares an SPDX-License-Identifier in a comment and is not listed;
# - a license or exception that an SPDX-License-Identifier names has no text
#   in LICENSES/<id>.txt (or, for MIT, the root LICENSE).
set -euo pipefail
src=$1 elixir=$2 otp=$3
manifest=$src/tests/notices/adapted.txt
scanned=("$src/crates/exnative-syntax/src" "$src/crates/exnative-syntax-tools/src" "$src/crates/exnative-lalr/src"
    "$src/crates/exnative-expander/src" "$src/crates/exnative-eval/src" "$src/crates/exnative-expander-tools/src")
scripts=$src/frontend
grammar=lib/elixir/src/elixir_parser.yrl
yecc=lib/parsetools/src/yecc.erl
tokenizer_sources=(lib/elixir/src/elixir_tokenizer.erl lib/elixir/src/elixir_interpolation.erl
    lib/elixir/unicode/tokenizer.ex)
failures=0
fail() {
    printf 'upstream notices: %s\n' "$*" >&2
    failures=$((failures + 1))
}

# The concluded_license of the first curation in pinned Elixir's .ort.yml
# whose path pattern matches $1, a path in the Elixir source: in a pattern,
# ** matches across directories, and * and ? within one.
curated_license() {
    local pattern license regex
    while IFS=$'\t' read -r pattern license; do
        regex=$(sed -e 's/[.+^$(){}|[\]/\\&/g' -e 's/\*\*/\x01/g' -e 's/\*/[^\/]*/g' \
            -e 's/?/[^\/]/g' -e 's/\x01/.*/g' <<<"$pattern")
        if [[ $1 =~ ^$regex$ ]]; then
            printf '%s\n' "$license"
            return
        fi
    done < <(awk '
        /^[[:space:]]*- path:/ { path = $0; sub(/^[^"]*"/, "", path); sub(/".*$/, "", path) }
        /^[[:space:]]*concluded_license:/ && path != "" {
            license = $0; sub(/^[^"]*"/, "", license); sub(/".*$/, "", license)
            print path "\t" license; path = ""
        }' "$elixir/.ort.yml")
}

# The notice of an upstream file as a Rust comment: the SPDX lines of its
# opening comments, and OTP's "Copyright ... All Rights Reserved." line as
# SPDX-FileCopyrightText. Other forms are read as well: SPDX-CopyrightText
# lines (OTP's to_chars.h) are written as SPDX-FileCopyrightText, and so are
# plain "// Copyright 2018 Ulf Adams" lines (OTP's Ryu sources) and the
# "# © 2024 Unicode®, Inc." lines of Unicode data files. A file with no
# SPDX-License-Identifier of its own takes its license, written first, from
# the licenseDeclared of the entry for it in the vendor.info beside it (OTP's
# Ryu sources and Unicode data), or else from pinned Elixir's ORT curations
# (its Unicode data). Such a file with no copyright line of its own takes the
# copyrightText of its vendor.info entry, if there is one.
notice() {
    local vendor lines license="" copyright=""
    vendor=$(dirname "$1")/vendor.info
    lines=$(awk '
        /^[[:space:]]*$/ { next }
        !/^[[:space:]]*(%|#|\/\/)/ { exit }
        /SPDX-(License-Identifier|FileCopyrightText|CopyrightText):/ {
            line = substr($0, index($0, "SPDX-"))
            sub(/^SPDX-CopyrightText:/, "SPDX-FileCopyrightText:", line)
            print "// " line; next
        }
        /^\/\/[[:space:]]*Copyright [0-9][0-9][0-9][0-9] / {
            print "// SPDX-FileCopyrightText: " substr($0, index($0, "Copyright")); next
        }
        /^#[[:space:]]*© [0-9][0-9][0-9][0-9] / {
            print "// SPDX-FileCopyrightText: " substr($0, index($0, "©")); next
        }
        /Copyright .*All Rights Reserved/ {
            print "// SPDX-FileCopyrightText: " substr($0, index($0, "Copyright"))
        }
    ' "$1")
    if ! grep -q 'SPDX-License-Identifier:' "$1"; then
        if [[ -f $vendor ]]; then
            IFS=$'\t' read -r license copyright < <(awk -v base="$(basename "$1")" '
                function value(line) {
                    sub(/^[^:]*:[[:space:]]*"/, "", line)
                    sub(/",?[[:space:]]*$/, "", line)
                    return line
                }
                /"ID"/ { license = ""; copyright = "" }
                /"licenseDeclared"/ { license = value($0) }
                /"copyrightText"/ { copyright = value($0) }
                index($0, "/" base "\"") { print license "\t" copyright; exit }
            ' "$vendor") || true
        elif [[ $1 == "$elixir"/* ]]; then
            license=$(curated_license "${1#"$elixir"/}")
        fi
        [[ -z $license ]] || printf '// SPDX-License-Identifier: %s\n' "$license"
        if [[ -n $copyright ]] && ! grep -q 'SPDX-FileCopyrightText:' <<<"$lines"; then
            printf '// SPDX-FileCopyrightText: %s\n' "$copyright"
        fi
    fi
    [[ -z $lines ]] || printf '%s\n' "$lines"
}

upstream_path() {
    case $1 in
        elixir:*) printf '%s\n' "$elixir/${1#elixir:}" ;;
        otp:*) printf '%s\n' "$otp/${1#otp:}" ;;
        *) return 1 ;;
    esac
}

# upstream_of holds each listed file's upstream paths, one per line: a file
# adapted from several upstream files is listed once for each.
declare -A upstream_of=() whole=() snippet_from=() snippet_to=()
# Whether file $1 is listed as adapted from upstream path $2.
from() {
    [[ $'\n'${upstream_of[$1]:-} == *$'\n'"$2"$'\n'* ]]
}
entries=0
while read -r path upstream functions; do
    [[ -z $path || $path == \#* ]] && continue
    entries=$((entries + 1))
    file=$src/$path
    if ! up=$(upstream_path "$upstream"); then
        fail "$path: unknown upstream $upstream"
        continue
    fi
    [[ -f $file ]] || { fail "$path: listed in tests/notices/adapted.txt but missing"; continue; }
    [[ -f $up ]] || { fail "$path: no upstream file $upstream"; continue; }
    expected=$(notice "$up")
    if ! grep -q 'SPDX-License-Identifier:' <<<"$expected"; then
        fail "$path: no license line found in $upstream"
        continue
    fi
    # A data file with no copyright line of its own (Unicode's UnicodeData.txt)
    # gives its license alone, unless its opening lines hold something like a
    # copyright that was not read.
    if ! grep -q 'SPDX-FileCopyrightText:' <<<"$expected" &&
        { grep -q 'SPDX-License-Identifier:' "$up" || grep -qE 'Copyright|©' < <(head -n 40 "$up"); }; then
        fail "$path: no copyright line found in $upstream"
        continue
    fi
    count=$(wc -l <<<"$expected")
    upstream_of[$path]+=${upstream#*:}$'\n'
    if [[ -z ${functions:-} ]]; then
        whole[$path]=1
        # The opening block of SPDX lines holds each upstream's notice.
        # A # comment (Elixir) is read as the // comment it would be in Rust.
        block=$(awk '/^(\/\/|#) SPDX-(License-Identifier|FileCopyrightText): / { sub(/^#/, "//"); print; next } { exit }' "$file")
        if [[ $'\n'$block$'\n' != *$'\n'"$expected"$'\n'* ]]; then
            fail "$path: does not open with the notice of $upstream:"
            printf '%s\n' "$expected" >&2
        fi
        continue
    fi
    begins=$(grep -n '^[[:space:]]*// SPDX-SnippetBegin$' "$file" | cut -d: -f1 || true)
    ends=$(grep -n '^[[:space:]]*// SPDX-SnippetEnd$' "$file" | cut -d: -f1 || true)
    if [[ $(wc -w <<<"$begins") != 1 || $(wc -w <<<"$ends") != 1 ]] || ((ends <= begins)); then
        fail "$path: needs one // SPDX-SnippetBegin line, then one // SPDX-SnippetEnd line"
        continue
    fi
    snippet_from[$path]=$begins
    snippet_to[$path]=$ends
    wanted=$(sed 's/SPDX-FileCopyrightText:/SPDX-SnippetCopyrightText:/' <<<"$expected")
    actual=$(sed -n "$((begins + 1)),$((begins + count))p" "$file" | sed 's/^[[:space:]]*//')
    if [[ $actual != "$wanted" ]]; then
        fail "$path: the snippet does not open with the notice of $upstream:"
        printf '%s\n' "$wanted" >&2
    fi
    IFS=, read -ra names <<<"$functions"
    for name in "${names[@]}"; do
        if ! sed -n "${begins},${ends}p" "$file" | grep -qE "^[[:space:]]*(pub(\([a-z]+\))? )?fn $name[(<]"; then
            fail "$path: fn $name is not between its SPDX-SnippetBegin and SPDX-SnippetEnd"
        fi
    done
done <"$manifest"

# Names of upstream functions, and occurrences in the scanned Rust of those
# names as file:line:name.
helpers=$(awk 'found && /^[a-z_][a-z0-9_]*\(/ { sub(/\(.*/, ""); print } /^Erlang code\./ { found = 1 }' "$elixir/$grammar" | sort -u)
yecc_names=$(grep -oE '^[a-z_][a-z0-9_]*\(' "$otp/$yecc" | tr -d '(' | grep _ | sort -u || true)
[[ -n $helpers ]] || fail "no functions found in the Erlang code of $grammar"
[[ -n $yecc_names ]] || fail "no functions with an underscore found in $yecc"
occurrences() { # NAMES PATTERN ROOT...
    local names=$1 pattern=$2
    shift 2
    grep -rnoE --include='*.rs' "$pattern" "$@" |
        sed -E 's/:fn /:/; s/:`([a-z0-9_]*)(\/[0-9]+)?`$/:\1/' |
        awk -F: 'NR == FNR { wanted[$1]; next } ($3 in wanted)' <(printf '%s\n' "$names") - || true
}

helper_hits=0
while IFS=: read -r file line name; do
    path=${file#"$src"/}
    if [[ -n ${whole[$path]:-} ]] && from "$path" "$grammar"; then
        helper_hits=$((helper_hits + 1))
        continue
    fi
    fail "$path:$line: fn $name has the name of a function in the Erlang code of Elixir's $grammar; code adapted from it keeps Elixir's notice and is listed in tests/notices/adapted.txt"
done < <(occurrences "$helpers" '\bfn [a-z_][a-z0-9_]*' "$src/crates/exnative-syntax/src" "$src/crates/exnative-syntax-tools/src")

yecc_hits=0
while IFS=: read -r file line name; do
    path=${file#"$src"/}
    if from "$path" "$yecc" &&
        { [[ -n ${whole[$path]:-} ]] || ((line > ${snippet_from[$path]:-0} && line < ${snippet_to[$path]:-0})); }; then
        yecc_hits=$((yecc_hits + 1))
        continue
    fi
    fail "$path:$line: $name is a function of OTP's $yecc; code adapted from it keeps OTP's notice and is listed in tests/notices/adapted.txt"
done < <(occurrences "$yecc_names" '(\bfn [a-z_][a-z0-9_]*|`[a-z_][a-z0-9_]*(/[0-9]+)?`)' "${scanned[@]}")

# The text of the string literals in Erlang or Elixir source $1, each
# escape breaking it: comments and character literals are skipped, and
# heredocs included.
literals() {
    local erl=0
    [[ $1 == *.erl ]] && erl=1
    awk -v erl="$erl" '
    {
        line = $0
        if (heredoc) {
            if (line ~ /^[[:space:]]*"""/) { heredoc = 0; print text; text = ""; next }
            gsub(/\\$/, "\n", line); gsub(/\\./, "\n", line)
            text = text "\n" line
            next
        }
        instr = 0
        for (i = 1; i <= length(line); i++) {
            c = substr(line, i, 1)
            if (!instr) {
                if ((erl && c == "$") || (!erl && c == "?")) { if (substr(line, i + 1, 1) == "\\") i++; i++; continue }
                if ((erl && c == "%") || (!erl && c == "#")) break
                if (substr(line, i, 3) == "\"\"\"") { heredoc = 1; text = ""; break }
                if (c == "\"") { instr = 1; out = ""; continue }
            } else if (c == "\\") { out = out "\n"; i++ }
            else if (c == "\"") { instr = 0; print out }
            else out = out c
        }
    }' "$1"
}
# The phrases of upstream source $1: runs of at least 32 characters and five
# spaces between escapes, interpolations, format directives and braces.
phrases() {
    literals "$1" |
        sed -E 's/~[-0-9.*]*t?[a-zA-Z]/\n/g; s/#\{[^}]*\}/\n/g; s/[{}%<>]/\n/g' |
        sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//' |
        awk 'length($0) >= 32 && gsub(/ /, " ") >= 5' | sort -u
}
phrase_hits=0
for upstream in "${tokenizer_sources[@]}"; do
    list=$(phrases "$elixir/$upstream")
    if [[ -z $list ]]; then
        fail "no message phrases found in $upstream"
        continue
    fi
    found=0
    while IFS= read -r file; do
        path=${file#"$src"/}
        if [[ -n ${whole[$path]:-} ]] && from "$path" "$upstream"; then
            phrase_hits=$((phrase_hits + 1))
            found=1
            continue
        fi
        fail "$path: holds the wording of Elixir's $upstream; text adapted from it keeps Elixir's notice and is listed in tests/notices/adapted.txt"
    done < <(grep -rlF --include='*.rs' -f <(printf '%s\n' "$list") "${scanned[@]}" || true)
    # A match that a broken pattern would lose: lexer/messages.rs holds
    # wording of each source.
    ((found)) || fail "found the wording of $upstream in no listed file, where lexer/messages.rs holds it"
done

while IFS= read -r file; do
    path=${file#"$src"/}
    [[ -n ${upstream_of[$path]+listed} ]] ||
        fail "$path: declares an SPDX-License-Identifier but is not listed in tests/notices/adapted.txt"
done < <(grep -rlE --include='*.rs' '^[[:space:]]*// SPDX-License-Identifier:' "${scanned[@]}" || true
    grep -rlE --include='*.exs' '^# SPDX-License-Identifier:' "$scripts" || true)

# Every license and exception an SPDX-License-Identifier names, in the
# scanned crates or a listed file, has its text.
licenses_named=0
while IFS= read -r id; do
    licenses_named=$((licenses_named + 1))
    if [[ $id == MIT ]]; then
        [[ -s $src/LICENSE ]] || fail "MIT is named in an SPDX-License-Identifier, but LICENSE is missing"
    elif [[ ! -s $src/LICENSES/$id.txt ]]; then
        fail "$id is named in an SPDX-License-Identifier, but LICENSES/$id.txt is missing"
    fi
done < <({
    grep -rhE --include='*.rs' '^[[:space:]]*// SPDX-License-Identifier:' "${scanned[@]}" || true
    for path in "${!upstream_of[@]}"; do
        grep -hE '^[[:space:]]*(//|#) SPDX-License-Identifier:' "$src/$path" || true
    done
} | sed -E 's/.*SPDX-License-Identifier:[[:space:]]*//' | tr ' ()' '\n\n\n' |
    grep -vE '^(AND|OR|WITH)?$' | sort -u)

# Matches that a broken pattern would lose: today's adapted code has both.
((helper_hits > 0)) || fail "found no function named after the grammar's Erlang code, where the adapted files have many"
((yecc_hits > 0)) || fail "found no citation of yecc.erl's functions, where table.rs has two"
((licenses_named > 0)) || fail "found no license named in an SPDX-License-Identifier, where the adapted files name several"


if ((failures > 0)); then
    exit 1
fi
printf 'upstream notices: %d adapted files keep the notices of their %d upstream files; %d functions named after the Erlang code of Elixir'"'"'s grammar, %d citations of yecc.erl'"'"'s functions and the wording of Elixir'"'"'s tokenizer in %d files are in code marked as adapted; the %d licenses they name have their texts\n' \
    "${#upstream_of[@]}" "$entries" "$helper_hits" "$yecc_hits" "$phrase_hits" "$licenses_named"
