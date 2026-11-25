#!/usr/bin/env bash
set -euo pipefail

launcher=$1
glibc_otp=$2
musl_otp=$3
example=$4
inputs=$5
report=$6
expected_elixir=$7
expected_otp=$8

mkdir -p -- "$TMPDIR/home" "$report"

fail() {
    printf 'OTP math comparison failed. %s\n' "$*" >&2
    exit 1
}

runtime() {
    local otp=$1
    shift
    env -i PATH="$otp/bin:$PATH" HOME="$TMPDIR/home" TMPDIR="$TMPDIR" LANG=C.UTF-8 \
        ERL_FLAGS='+S 2:2' ERL_CRASH_DUMP_SECONDS=0 "$launcher" "$@"
}

provenance() {
    local variant=$1 otp=$2 metadata beam
    local -a lines
    metadata=$(runtime "$otp" -e '
      IO.puts(System.version())
      version_file = Path.join([to_string(:code.root_dir()), "releases",
        to_string(:erlang.system_info(:otp_release)), "OTP_VERSION"])
      IO.puts(String.trim(File.read!(version_file)))
      IO.puts(File.read_link!("/proc/self/exe"))
      IO.puts(File.read!("/proc/self/maps"))
    ')
    mapfile -t lines <<< "$metadata"
    [[ ${lines[0]} == "$expected_elixir" && ${lines[1]} == "$expected_otp" ]] ||
        fail "$variant ran unexpected Elixir or OTP versions."
    beam=${lines[2]}
    [[ $beam == "$otp"/lib/erlang/erts-*/bin/beam.smp ]] ||
        fail "$variant's launcher selected a different BEAM executable."

    readelf -Wl "$beam" > "$TMPDIR/beam-$variant.program"
    readelf -Wd "$beam" > "$TMPDIR/beam-$variant.dynamic"
    readelf --wide --dyn-syms "$beam" > "$TMPDIR/beam-$variant.symbols"

    case $variant in
        glibc)
            grep -q 'Requesting program interpreter: .*/ld-linux-x86-64.so.2' "$TMPDIR/beam-$variant.program" ||
                fail 'The glibc BEAM has a different ELF interpreter.'
            grep -q 'Shared library: \[libm.so.6\]' "$TMPDIR/beam-$variant.dynamic" ||
                fail 'The glibc BEAM does not require libm.so.6.'
            grep -Eq '/[^ ]*-glibc-[^/]*/lib/libm\.so\.6$' <<< "$metadata" ||
                fail 'The glibc run did not map the expected libm.'
            ;;
        musl)
            grep -q 'Requesting program interpreter: .*/ld-musl-x86_64.so.1' "$TMPDIR/beam-$variant.program" ||
                fail 'The musl BEAM has a different ELF interpreter.'
            grep -Eq '/[^ ]*-musl-[^/]*/lib/(libc\.so|ld-musl-x86_64\.so\.1)$' <<< "$metadata" ||
                fail 'The musl run did not map the expected libc.'
            ;;
    esac

    for symbol in cos exp log sin; do
        awk -v symbol="$symbol" '
          $7 == "UND" && ($8 == symbol || index($8, symbol "@") == 1) {found=1}
          END {exit !found}
        ' "$TMPDIR/beam-$variant.symbols" || fail "The $variant BEAM does not import $symbol."
    done

    printf '%s\tElixir %s\tOTP %s\n' "$variant" "${lines[0]}" "${lines[1]}"
    awk '/Requesting program interpreter/' "$TMPDIR/beam-$variant.program"
    awk '/NEEDED.*(libm\.so|libc\.so)/' "$TMPDIR/beam-$variant.dynamic"
    awk '/\/[^ ]*-(glibc|musl)-[^/]*\/lib\/(libm\.so\.6|libc\.so(\.6)?|ld-[^/]+)$/ {print $NF}' \
        <<< "$metadata" | sort -u
}

{
    provenance glibc "$glibc_otp"
    provenance musl "$musl_otp"
} > "$report/runtime.txt"

runtime "$glibc_otp" "$example" < "$inputs" > "$report/glibc.tsv"
runtime "$musl_otp" "$example" < "$inputs" > "$report/musl.tsv"

runtime "$glibc_otp" "$example" < "$inputs" > "$TMPDIR/glibc-repeat.tsv"
runtime "$musl_otp" "$example" < "$inputs" > "$TMPDIR/musl-repeat.tsv"
diff -u "$report/glibc.tsv" "$TMPDIR/glibc-repeat.tsv"
diff -u "$report/musl.tsv" "$TMPDIR/musl-repeat.tsv"

paste "$report/glibc.tsv" "$report/musl.tsv" | awk -v rows="$(wc -l < "$inputs")" '
    BEGIN { FS = OFS = "\t" }
    NR == 1 {
        header = "function\tinput\tinput_bits\tresult\tresult_bits"
        if ($0 != header OFS header) {
            print "Unexpected Elixir output header" > "/dev/stderr"
            exit 1
        }
        print "function", "input", "input_bits", "glibc_result", "glibc_result_bits",
            "musl_result", "musl_result_bits", "different"
        next
    }
    NF != 10 || $1 != $6 || ("s" $2) != ("s" $7) || ("s" $3) != ("s" $8) ||
        $3 !~ /^[0-9a-f]{16}$/ || $5 !~ /^[0-9a-f]{16}$/ || $10 !~ /^[0-9a-f]{16}$/ {
        print "Mismatched operand or invalid output at row " NR > "/dev/stderr"
        exit 1
    }
    {
        differs = (("s" $5) != ("s" $10))
        count += differs
        print $1, $2, $3, $4, $5, $9, $10, (differs ? "yes" : "no")
    }
    END {
        if (NR != rows + 1 || count == 0) {
            print "Expected all Elixir inputs and at least one distinct output bit pattern" > "/dev/stderr"
            exit 1
        }
    }
' > "$report/comparison.tsv"
