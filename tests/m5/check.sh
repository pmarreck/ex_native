#!/usr/bin/env bash
# shellcheck disable=SC2016
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
sources=$2
paths=$3
examples=$4
setup bit-segments
export LC_ALL=C.UTF-8

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths"
}

pair() {
    local status=$1 app=$2 source_file=$3 entry=$4 executable
    shift 4
    if [[ $source_file != /* ]]; then source_file=$sources/$source_file.ex; fi
    run "$status" elixir -r "$source_file" -e "$entry()" -- "$@"
    cp "$stdout" beam.out && cp "$stderr" beam.err || exit
    executable=$(artifact "$app" executable) || exit
    run "$status" "$executable" "$@"
    cmp -s "$stdout" beam.out || { diff -u beam.out "$stdout" >&2; die "stdout differs for $app"; }
}

check() {
    local app=$1 source_file=$2 entry=$3 output_text=$4
    shift 4
    pair 0 "$app" "$source_file" "$entry" "$@"
    expect_bytes "$stdout" "$output_text"
}

check_clean() {
    check "$@"
    expect_bytes beam.err ''
    expect_bytes "$stderr" ''
}

check_failure() {
    local app=$1 source_file=$2 entry=$3 output_text=$4 error=$5 diagnostic
    shift 5
    pair 1 "$app" "$source_file" "$entry" "$@"
    expect_bytes "$stdout" "$output_text"
    diagnostic=$(cat beam.err; printf '.') || exit
    [[ ${diagnostic%.} == *"$error"* ]] || { cat beam.err >&2; die "unexpected reference error for $app"; }
    expect_bytes "$stderr" "$error"
}

truths() {
    local n=$1
    printf -v truth_lines '%*s' "$n" ''
    truth_lines=${truth_lines// /$'true\n'}
}

prefix=$'true\ntrue\n5\n-1234\nbit mismatch\nbit mismatch\n-9223372036854775808\n'
check segments segments NativeBitFields.main "$prefix"$'0\n'
check segments segments NativeBitFields.main "$prefix"$'65\n' A
check segments segments NativeBitFields.main "$prefix"$'2\n266\n0\n' AB
check segments segments NativeBitFields.main "$prefix"$'binary mismatch\n' ABC
truths $((18 * 8 * 2 * 2 + 8 * 2))
check widths segments NativeBitFields.widths "$truth_lines"

for word in café ''; do
    check_clean bit-bindings bit-bindings NativeBitBindings.main \
        $'new byte\nold byte\nBA\n66\npayload\nwidth\nsuffix\n'"$word"$'!\n1\n' "$word"
done
for mode in valid invalid raise; do
    case $mode in
        valid) result='"AB"' ;;
        invalid) result='invalid size' ;;
        raise) result='later operand raised' ;;
    esac
    check_clean bit-construction-order bit-bindings NativeBitBindings.construction_order \
        $'first\nsize\nsecond\n'"$result"$'\n' "$mode"
done

codec=$examples/binary-codec.ex
codec_case() {
    local output_text=$1
    shift
    check_clean binary-codec "$codec" ExNativeBinaryCodec.main "$output_text" "$@"
    local small
    small=$(artifact small-codec executable) || exit
    run 0 "$small" "$@"
    expect_bytes "$stdout" "$output_text"
    expect_bytes "$stderr" ''
}
printf -v limit '%65535s' ''
limit=${limit// /x}
codec_case $'14\n17\nhello\n'
codec_case $'9\n17\n\n' roundtrip ''
codec_case $'14\n17\ncafé\n' roundtrip café
codec_case $'65544\n17\n'"$limit"$'\n' roundtrip "$limit"
codec_case $'outside_packet_limits\n' roundtrip "${limit}x"
codec_case $'bad_checksum\n' checksum
codec_case $'bad_frame\n' truncated
codec_case $'bad_version\n' version
codec_case $'bad_frame\n' padding
codec_case $'outside_packet_limits\n' flags
codec_case $'raw bytes preserved\n' raw
codec_case $'true\n' vector
ordinary=$(artifact binary-codec executable) && small=$(artifact small-codec executable) || exit
ordinary_bytes=$(stat -Lc %s "$ordinary") && small_bytes=$(stat -Lc %s "$small") || exit
((small_bytes * 2 < ordinary_bytes)) || die 'small codec exceeds its size budget'
run 0 readelf -l -d "$small"
if grep -Eq 'INTERP|\(NEEDED\)' "$stdout"; then die 'small codec depends on a dynamic loader'; fi
evidence=$(artifact small-codec evidence) || exit
# The codec has no atom raise with a supplied stack. Keep the error
# variant and all of its match arms out of both runtime preferences.
test -s "$evidence/main.rs" || die "missing small codec source"
if grep -Fq TracedAtom "$evidence/main.rs"; then die "unused traced atom in small codec"; fi
grep -Fq 'panic = "immediate-abort"' "$evidence/Cargo.toml" || die 'missing small panic strategy'
jq -es '
    [ .[] | select(.reason == "compiler-artifact") | .target.name ] as $crates |
    (["exnative-application", "ibig"] - $crates == []) and
    ($crates | all(. != "core" and . != "alloc" and . != "std" and . != "panic_abort"))
' "$evidence/cargo-build.jsonl" >/dev/null || die 'wrong small codec build trace'

clip=$examples/grapheme-clip.ex
family='é👨‍👩‍👧‍👦🇺🇸'
printf -v extended '%512s' ''
extended=a${extended// /$'\u0301'}
check_clean grapheme-clip "$clip" ExNativeGraphemeClip.main $'á👩‍🔬\n'
check_clean grapheme-clip "$clip" ExNativeGraphemeClip.main "$family"$'\n' 3 "${family}Z"
check_clean grapheme-clip "$clip" ExNativeGraphemeClip.main "$extended"$'\n' 1 "${extended}Z"
check_clean grapheme-clip "$clip" ExNativeGraphemeClip.main $'\r\n\n' 1 $'\r\nline'
check_clean grapheme-clip "$clip" ExNativeGraphemeClip.main $'\n' 0 ignored
check_clean grapheme-clip "$clip" ExNativeGraphemeClip.main $'\n' -20 ignored
check_clean grapheme-clip "$clip" ExNativeGraphemeClip.main $'👩‍🔬!\n' 999999999999999999999999999 '👩‍🔬!'
check_clean grapheme-clip "$clip" ExNativeGraphemeClip.main $'true\n' raw

pair 0 raw-bytes raw-bytes NativeRawBytes.main
printf '128\ntrue\nfalse\n3\n24\n1\n3\nA\x00B\n' >raw.expected
cmp -s "$stdout" raw.expected || die 'raw bytes changed'
pair 1 invalid-text raw-bytes NativeRawBytes.invalid_text
expect_bytes "$stdout" $'before\n'
grep -Fq '(ArgumentError) argument error' beam.err || die 'missing Elixir invalid text error'
grep -Fq '(ArgumentError) argument error' "$stderr" || die 'missing native invalid text error'

prefix=$'ABC\ntrue\n65\nBC\n'
suffix=$'AB\n16\nAB\n67\nD\n\n66\n\nsize mismatch\nsize mismatch\nsize mismatch\nAB\nsize mismatch\nAB\nunit mismatch\n\n'
check slices slices NativeBitSlices.main "$prefix"$'empty\n'"$suffix"
check slices slices NativeBitSlices.main "$prefix"$'120\nyz\n'"$suffix" xyz
check slices slices NativeBitSlices.main "$prefix"$'97\n\n'"$suffix" a
check slice-large slices NativeBitSlices.edge_sizes $'AB\nsize mismatch\nsize mismatch\n'
prefix=$'ABC\nsize mismatch\nABC\nsize mismatch\n'
check slice-expressions slices NativeBitSlices.size_expressions "$prefix"$'AB\n'
check slice-expressions slices NativeBitSlices.size_expressions "$prefix"$'size mismatch\n' 2
pinned() {
    check pinned-prefixes slices NativeBitSlices.pinned_prefixes $'rest\nrest\nmiss\nmiss\n2\nmiss\n0\nmiss\n' "$@"
    expect_bytes "$stderr" ''
}
pinned
pinned ''
pinned 'needle with more bytes'
check binary-part slices NativeBitSlices.parts $'input\nstart\nlength\nBC\nBC\ntrue\ntrue\nmatched\nguard_mismatch\nguard_mismatch\n67\n'
check_clean binary-part-buffer buffer-views NativeAlignedBufferViews.main \
    $'{"bcabcabc", "ca", "abcabcabc!"}\n{<<196, 198>>, <<198>>, ""}\n' abc
check_clean binary-part-buffer buffer-views NativeAlignedBufferViews.main \
    $'{"afécafécafé", <<102, 195>>, "cafécafécafé!"}\n{<<194, 205>>, <<205>>, ""}\n' café
while IFS='|' read -r label argument; do
    if [[ -z $argument ]]; then
        message=$'** (ArgumentError) argument error\n'
    else
        printf -v message '** (ArgumentError) errors were found at the given arguments:\n\n  * %s argument: out of range\n\n' "$argument"
    fi
    check_failure binary-part-errors slices NativeBitSlices.invalid_part '' "$message" "$label"
done <<'PARTS'
length|3rd
position|2nd
negative|2nd
pair-position|
pair-length|2nd
wide-position|
wide-negative|2nd
wide-length|3rd
minimum-length|3rd
PARTS

prefix=$'true\ntrue\ntrue\ntrue\n18364758544493064720\n15762207071530121241413\n-15762207071530121241413\n0\n-1\nmismatch\nmismatch\n'
check wide-integers wide-integers NativeWideBitIntegers.main "$prefix"$'not two bytes\n'
read -r native_endian < <(printf AB | od -An -tu2) || die 'could not decode native endianness'
check wide-integers wide-integers NativeWideBitIntegers.main "$prefix$native_endian"$'\n' AB
check wide-wildcard wide-integers NativeWideBitIntegers.skip $'wide match\n'

check bit-slices bit-slices NativeBitstringSlices.main \
    $'false\ntrue\n3\n1\nfalse\ntrue\ntrue\n16\nfalse\nB\ntrue\ntrue\n8\n1\ntrue\nfalse\nfalse\n3\ntrue\nother tail\ntrue\ntrue\n0\n0\nfalse\nfalse\nfalse\n1\nfalse\none bit\nsize mismatch\ntrue\ntrue\ntrue\n'
terms=('' 0 1 1111110 1111111 00000000 10000000 1101100101 1101100101 1101100101000000 1101100101000000 1101100110)
output_text=''
for left in "${terms[@]}"; do
    for right in "${terms[@]}"; do
        if [[ $left < $right ]]; then output_text+=$'less\n'
        elif [[ $left > $right ]]; then output_text+=$'greater\n'
        else output_text+=$'equal\n'
        fi
    done
done
check bit-order bit-slices NativeBitstringSlices.ordering "$output_text"$'true\ntrue\n'
check decoded-segments decoded-segments NativeDecodedSegments.main \
    $'233\n119070\n128161\n0\nbad utf8\nbad utf8\nbad utf8\n65536\nbad utf16\nbad utf16\n1114111\nbad utf32\nbad utf32\ntrue\ntrue\ntrue\ntrue\ntrue\nbad float\nbad float\nbad float\nbad float\n'

truths 8
check construction construction NativeBitConstruction.main $'55\nAB\n'"$truth_lines"
check construction construction NativeBitConstruction.main $'-9\nA\n'"$truth_lines" A
check construction construction NativeBitConstruction.main $'-9\n\n'"$truth_lines" ''
segment_failure() {
    local diagnostic
    printf -v diagnostic "** (ArgumentError) construction of binary failed: segment 1 of type '%s': %s\n" "$5" "$6"
    check_failure "$1" "$2" "$3" "$4" "$diagnostic"
}
segment_failure construction-negative construction NativeBitConstruction.negative $'value\nsize\n' \
    integer 'expected a non-negative integer as size but got: -1'
segment_failure construction-short construction NativeBitConstruction.short '' \
    binary 'the value "A" is shorter than the size of the segment'
segment_failure construction-unit construction NativeBitConstruction.invalid_unit '' \
    binary 'the size of the value <<3::size(2)>> is not a multiple of the unit for the segment'

for text in '' abc 'café🍊' 0123456789ABCDEF9876543210; do
    count=$(printf '%s' "$text" | od -An -v -tu1 | awk '
        { for (i = 1; i <= NF; i++) for (byte = $i; byte > 0; byte = rshift(byte, 1)) total += and(byte, 1) }
        END { print total + 0 }') || die 'could not count input bits'
    run 0 elixir -e '
        count = System.argv() |> hd() |> String.to_integer()
        large = 123_456_789_012_345_678_901
        Enum.each([count, large, count + 4 - large, count + large], &IO.puts/1)
    ' -- "$count"
    output_text=$(cat "$stdout"; printf '.') || exit
    output_text=${output_text%.}
    bits=100001111110010110111
    for ((width=0; width<18; width++)); do
        slice=${bits:0:width}
        ones=${slice//0/}
        printf -v known '%d\n%d\n' "${#ones}" "$((- ${#ones}))"
        output_text+=$known
    done
    check_clean bit-population population NativePopulationFold.main "$output_text" "$text"
done
evidence=$(artifact bit-population evidence) || exit
jq -e '
    (.capabilities["bit-population-count"] | index("NativePopulationFold.count/2") != null) and
    (.capabilities["tail-loop"] | index("NativePopulationFold.signed_count/2") != null)
' "$evidence/reachability.json" >/dev/null || die 'missing population count graph'
grep -Fq '.bit_view().count_ones()' "$evidence/main.rs" || die 'missing native popcount'

check encoding encoding NativeBitEncoding.main "$truth_lines"
check encoding encoding NativeBitEncoding.main "$truth_lines" float
segment_failure encoding-width encoding NativeBitEncoding.invalid_float '' \
    float 'expected one of the supported sizes 16, 32, or 64 but got: 8'
segment_failure encoding-scalar encoding NativeBitEncoding.invalid_scalar '' \
    utf8 'expected a non-negative integer encodable as utf8 but got: 55296'

body=$'code points é\ncafé/€\none\ntwo\none\\ntwo\nraw\\n\ntrue\ntrue\n'
check chardata chardata NativeChardata.main $'5\ncafé💡\n'"$body"$'\ntrue\n'
check chardata chardata NativeChardata.main $'2\né\n'"$body"$'é\ntrue\n' $'e\u0301'
check_failure chardata-list chardata NativeChardata.bad_list '' $'** (UnicodeConversionError) invalid code point 55296\n'
check_failure chardata-binary chardata NativeChardata.bad_binary '' \
    $'** (UnicodeConversionError) incomplete encoding starting at <<226, 130>>\n'
check_failure chardata-puts chardata NativeChardata.bad_puts $'before\n' $'** (ArgumentError) argument error\n'
while IFS='|' read -r mode detail; do
    check_failure chardata-invalid-segments chardata NativeChardata.invalid_segments '' \
        "** (UnicodeConversionError) $detail"$'\n' "$mode"
done <<'SEGMENTS'
later-binary|invalid encoding starting at <<255>>
interrupted|invalid encoding starting at <<226>>
invalid-continuation|invalid encoding starting at <<226>>
incomplete|incomplete encoding starting at <<226, 130>>
after-split|invalid encoding starting at <<255, 97>>
SEGMENTS
check calendar chardata NativeChardata.calendar $'2024\n2\n29\n12\n123456\n6\n29\n56\nEtc/UTC\n0\n'

run 0 elixir -e 'IO.inspect(:unicode_util.spec_version())'
expect_bytes "$stdout" $'{16, 0}\n'
suffix=$'0\n1\n1\n1\n1\n1\n2\n2\n2\n1\n'
check graphemes graphemes NativeGraphemes.main $'1\n3\n'"$suffix"
check graphemes graphemes NativeGraphemes.main $'3\n3\n'"$suffix" abc
check graphemes graphemes NativeGraphemes.main $'1\n8\n'"$suffix" '🇺🇸'
check grapheme-big graphemes NativeGraphemes.big $'9223372036854775810\n'
suffix=$'true\ntrue\n'
check grapheme-slices graphemes NativeGraphemes.slices $'2\ntrue\n3\n1\ntrue\n1\n'"$suffix"
check grapheme-slices graphemes NativeGraphemes.slices $'0\ntrue\nempty\ntrue\nempty last\n'"$suffix" ''
check grapheme-slices graphemes NativeGraphemes.slices $'2\ntrue\n8\n1\ntrue\n1\n'"$suffix" '🇺🇸a'
extended=e${extended:1}
check grapheme-slices graphemes NativeGraphemes.slices $'2\ntrue\n2049\n1\ntrue\n1\n'"$suffix" "$extended${extended:1}Z"

run 0 elixir -e 'IO.puts(:re.version())'
expect_bytes "$stdout" $'10.47 2025-10-21\n'
truths 7
regex_result() {
    local selected=$1
    shift
    check regex regex NativeRegexFixture.main "$selected"$'\n'"$truth_lines"$'false\ntrue\n' "$@"
}
regex_result true
regex_result true word-word
regex_result false word-other
check regex-captures regex NativeRegexFixture.captures $'missing_optional\ntrue\ntrue\ntrue\n'
check regex-captures regex NativeRegexFixture.captures $'all_captured\ntrue\ntrue\ntrue\n' 'xabc!'
check regex-captures regex NativeRegexFixture.captures $'no_match\ntrue\ntrue\ntrue\n' 'x!'
message=$'** (ArgumentError) argument error\n'
for entry in invalid invalid_capture; do
    app=regex-invalid
    if [[ $entry == invalid_capture ]]; then app=regex-captures-invalid; fi
    pair 1 "$app" regex "NativeRegexFixture.$entry"
    grep -Fxq -- "${message%$'\n'}" beam.err || die 'missing Elixir regex argument error'
    expect_bytes "$stderr" "$message"
done
truths 5
check regex-options regex NativeRegexFixture.capture_options "$truth_lines"$'pattern\nsubject\noffset\nsecond offset\ntrue\n'
check_failure regex-options-invalid regex NativeRegexFixture.invalid_offset '' "$message"
for input in beyond largest; do
    check_failure regex-options-invalid regex NativeRegexFixture.invalid_offset '' "$message" "$input"
done
for input in negative wide large; do
    check_failure regex-options-invalid regex NativeRegexFixture.invalid_offset '' \
        $'** (ArgumentError) errors were found at the given arguments:\n\n  * 3rd argument: invalid options\n' "$input"
done
check regex-options-named-maps regex NativeRegexFixture.named_maps "$truth_lines"
truths 7
check regex-options-named regex NativeRegexFixture.named_selection "$truth_lines"
check regex-options-duplicates regex NativeRegexFixture.duplicate_names \
    $'["a", ""]\n["", "b"]\n[""]\ntrue\nnil\n'
legacy_sigil=$(grep -nF 'IO.puts(Regex.match?(~R/' "$sources/regex.ex") || exit
printf -v legacy_warning '%s\n  %s:%s: %s\n\n' 'warning: ~R/.../ is deprecated, use ~r/.../ instead' \
    "$sources/regex.ex" "${legacy_sigil%%:*}" 'NativeRegexFixture.main/0'
expect_bytes beam.err "$legacy_warning"
expect_bytes "$stderr" ''

truths 5
dynamic_result() {
    local matched=$1
    shift
    matched+=$'\n'
    check regex-dynamic regex NativeRegexFixture.dynamic_compile \
        $'source\ntrue\ntrue\n'"$matched"$'false\n'"$matched"$'false\n'"$truth_lines$matched" "$@"
}
dynamic_result true
dynamic_result false item
check_failure regex-dynamic-invalid regex NativeRegexFixture.invalid_dynamic_compile '' \
    $'** (Regex.CompileError) missing closing parenthesis at position 1\n'
check_failure regex-dynamic-invalid regex NativeRegexFixture.invalid_dynamic_compile '' \
    $'** (Regex.CompileError) quantifier does not follow a repeatable item at position 1\n' '*one'
while IFS='|' read -r mode value; do
    callback=''
    if [[ $mode == record ]]; then callback=$'converting label\n'; fi
    printf -v output_text 'interpolating\n%s^%s$\n%svalue=%s\n%strue\n' "$callback" "$value" "$callback" "$value" "$callback"
    check regex-dynamic-values regex NativeRegexFixture.dynamic_values "$output_text" "$mode"
    expect_bytes "$stderr" ''
done <<'VALUES'
atom|café
nil|
integer|-123456789012345678901234567890
list|β_word
text|text
record|label_foo
VALUES
run 1 elixir -r "$sources/regex.ex" -e 'NativeRegexFixture.missing_conversion()'
grep -Fq Protocol.UndefinedError "$stderr" || die 'missing protocol error from Elixir'
grep -Fq String.Chars "$stderr" || die 'missing protocol identity in Elixir error'
run 1 exn check "$sources/regex.ex" --entry NativeRegexFixture.missing_conversion/0 --native
grep -Fq 'error[EXN-PROTOCOL]' "$stderr" || die 'missing protocol diagnostic'
grep -Fq NativeInterpolationMissing "$stderr" || die 'missing protocol subject'
evidence=$(artifact regex-dynamic-values evidence) || exit
jq -e '.functions | has("String.Chars.NativeInterpolationLabel.to_string/1")' \
    "$evidence/reachability.json" >/dev/null || die 'missing reached conversion callback'

compile_result() {
    local expected_output=$1
    shift
    check regex-dynamic-result regex NativeRegexFixture.compile_result $'compile input\n'"$expected_output" "$@"
    expect_bytes "$stderr" ''
}
compile_result $'word\ntrue\n'
compile_result $'item\nfalse\n' item
compile_result $'missing closing parenthesis\n1\nmissing closing parenthesis at position 1\n' '('
compile_result $'missing closing parenthesis\n3\nmissing closing parenthesis at position 3\n' 'é('
limit_reached() {
    printf 'regex ~r/(*%s=1)(a+)+$/ could not complete the match because it reached :%s, see the "Match limits" section in the Regex docs\n' "$1" "$2"
}
matching=$(limit_reached LIMIT_MATCH match_limit)
depth=$(limit_reached LIMIT_DEPTH match_limit_recursion)
printf -v limits '%s\n' false "$matching" "$depth" "$matching" "$matching" "$matching" "$matching" \
    "$matching" system_limit 0 0 2
check regex-limits regex NativeRegexFixture.limits "$limits"
expect_bytes "$stderr" ''
pair 0 regex-stacks regex-stacks NativeRegexStacks.main
expect_bytes "$stderr" ''
[[ $(grep -c '"lib/regex.ex"' "$stdout") == 27 ]] || die 'unexpected library frames of regex errors'
check binary-search regex NativeRegexFixture.bytes_only $'true\n'
evidence=$(artifact binary-search evidence) || exit
if grep -Fq pcre2_compile_8 "$evidence/main.rs"; then die 'binary search included PCRE2'; fi
evidence=$(artifact regex evidence) || exit
grep -Fq pcre2_compile_8 "$evidence/main.rs" || die 'regex omitted PCRE2'
if grep -Fq re_exported_pattern "$evidence/main.rs"; then die 'regex includes exported BEAM pattern'; fi
app=$(artifact regex executable) || exit
run 0 readelf -d "$app"
if grep -Fq NEEDED "$stdout"; then die 'regex has a dynamic dependency'; fi

truths 4
check_clean word-sigil chardata NativeChardata.word_sigil $'4\nhead\ncafé\ntea\ntail\n'"$truth_lines"
check_clean word-sigil chardata NativeChardata.word_sigil $'2\nhead\ntail\n'"$truth_lines" ''
spaces=($'\t' $'\n' $'\v' $'\f' $'\r' ' ' $'\u0085' $'\u1680' $'\u2000' $'\u2001' $'\u2002' $'\u2003'
    $'\u2004' $'\u2005' $'\u2006' $'\u2008' $'\u2009' $'\u200a' $'\u2028' $'\u2029' $'\u205f' $'\u3000')
all_spaces=''
words=(head)
for ((i=0; i<${#spaces[@]}; i++)); do
    all_spaces+="w$i${spaces[i]}"
    words+=("w$i")
done
all_spaces+="w$i"
words+=("w$i" tail)
printf -v output_text '%s\n' "${#words[@]}" "${words[@]}"
check_clean word-sigil chardata NativeChardata.word_sigil "$output_text$truth_lines" "$all_spaces"

check_clean word-sigil-charlists chardata NativeChardata.word_sigil_charlists \
    $'4\nhead\n50\né\ntail\ntrue\nmapper\nitems\na\nb\na50 é\nb50 é\n0\n'
check_clean word-sigil-charlists chardata NativeChardata.word_sigil_charlists \
    $'4\nhead\nβ\ntea\ntail\ntrue\nmapper\nitems\na\nb\naβ\u2009tea\nbβ\u2009tea\n1\n' $'β\u2009tea'
truths 12
check_clean trim-edges chardata NativeChardata.trim_edges $'café\ntrue\ntrue\n'"$truth_lines"
check_clean trim-edges chardata NativeChardata.trim_edges $'界\ntrue\ntrue\n'"$truth_lines" 界
check_clean trim-edges chardata NativeChardata.trim_edges $'\nfalse\nfalse\n'"$truth_lines" ''
pair 1 trim-empty-pattern chardata NativeChardata.trim_empty_pattern
expect_bytes "$stdout" ''
for file in beam.err "$stderr"; do
    head -n 1 "$file" >banner || exit
    expect_bytes banner $'** (ArgumentError) cannot use an empty string as the match to replace\n'
done

# Retain the edge bit patterns and a deterministic corpus of 2,048 full-width samples.
run 0 elixir -e '
    import Bitwise
    :rand.seed(:exsss, {816, 0, 1})
    for _ <- 1..2048 do
      IO.puts((:rand.uniform(1 <<< 64) - 1) |> Integer.to_string(16) |> String.pad_leading(16, "0") |> String.downcase())
    end
'
mapfile -t random_bits <"$stdout"
[[ ${#random_bits[@]} == 2048 ]] || die 'wrong float corpus size'
corpus=(0000000000000000 8000000000000000 3ff0000000000000 7ff0000000000000 7ff8000000000000
    0000000000000001 000fffffffffffff 0010000000000000 7fefffffffffffff ffefffffffffffff "${random_bits[@]}")
pair 0 float-text float-text NativeFloatText.main "${corpus[@]}"
expect_bytes beam.err ''
expect_bytes "$stderr" ''
head -n 8 "$stdout" >prefix || exit
expect_bytes prefix $'0.0\n0.0\n-0.0\n-0.0\n1.0\n1\ninvalid\ninvalid\n'
count=0
for bits in "${corpus[@]}"; do
    [[ $bits =~ ^[[:xdigit:]]{16}$ ]] || die 'invalid float corpus bit pattern'
    if (( (16#$bits >> 52 & 2047) == 2047 )); then ((count+=1)); else ((count+=2)); fi
done
[[ $(wc -l <"$stdout") == "$count" ]] || die 'float output has wrong line count'
check_clean regex-dynamic-floats float-text NativeFloatText.regex $'^-0.0$\n'
check_clean regex-dynamic-floats float-text NativeFloatText.regex $'^42$\n' integer

replace_case() {
    check_clean regex-replace regex-replace NativeRegexReplace.main "$@"
}
replace_case $'1 2 \n3 +\n\n4\n\\ trailing\n' rpn $'1 2 \\ discard these\n3 +\n\\ another\n4\n\\ trailing'
replace_case $'1 2 +\n\n' rpn $'1 2 +\n'
replace_case $'\n' rpn ''
replace_case $'[|b|] [a|ab|] [|b|]\n' plain '(a)?b' 'b ab b' '[\1|\g{0}|\99]'
replace_case $'\\a\\x_\\a\\x\n' plain '(a)' a_a '\\\g{1}\x'
replace_case $'XbXXbX\n' plain 'a*' baab X
replace_case $'XXXbX\n' plain '(?:|a)' ab X
replace_case $'xxxx xxyx xxx\n' plain '\b|a' 'xa ay a' x
replace_case $'X\n' plain '^|$' '' X
replace_case $'abc!z!z\n' plain '(?=z)' abczz '!'
replace_case $'X\r\nXbX\r\nX\n' plain '(*CRLF)a*' $'\r\nb\r\n' X
replace_case $'|c|a|f|é|🙂|\n' unicode '' 'café🙂' '|'
replace_case $'x????y\n' unicode '(?=é)|é' xééy '?'
replace_case $'abc\n' plain q abc '\g{broken}'
replace_case $'\\g{bc\n' plain a abc '\g{'
replace_case $'[b]-ab\n' first-template ab-ab
replace_error() {
    local expected_error=$1 replacement=$2 actual
    pair 1 regex-replace regex-replace NativeRegexReplace.main plain a abc "$replacement"
    expect_bytes "$stdout" ''
    for file in beam.err "$stderr"; do
        actual=$(cat "$file"; printf '.') || exit
        [[ $actual == "$expected_error"* ]] || { cat "$file" >&2; die 'wrong replacement error'; }
    done
}
prefix=$'** (MatchError) no match of right hand side value:\n\n    '
replace_error "$prefix"$'{[], "broken}"}\n\n' '\g{broken}'
replace_error "$prefix"$'{~c"12", "broken}"}\n\n' '\g{12broken}'
replace_error $'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a textual representation of an integer\n' '\g{}'

printf -v tail_text '%60s' ''
tail_text=" ${tail_text// /a}c"
callback_case() {
    check_clean regex-replace-callback regex-replace NativeRegexReplace.callbacks "$@"
}
callback_case $'b\nab\nb\n[|!] [a|!] [|!]\n' callback 'b ab b'
callback_case $'b\n[] ab b\n' first-callback 'b ab b'
callback_case $'|é|\n' zero-arity é
callback_case $'abc\n' no-match abc
callback_case $'replacement called\nx'"$tail_text"$'\n' limit-first "b$tail_text"
while IFS='|' read -r mode reason; do
    case $mode in
        limit) pattern='~r/(*LIMIT_MATCH=6)b|(a+)+$/' ;;
        depth) pattern='~r/(*LIMIT_DEPTH=1)(a+)+$/i' ;;
        limit-options) pattern='Regex.compile!("(*LIMIT_MATCH=1)(a+)+$", [:unicode])' ;;
    esac
    pair 1 regex-replace-callback regex-replace NativeRegexReplace.callbacks "$mode" "b$tail_text"
    expect_bytes "$stdout" ''
    for file in beam.err "$stderr"; do
        head -n 1 "$file" >banner || exit
        expect_bytes banner "** (SystemLimitError) regex $pattern could not complete the match because it reached :$reason, see the \"Match limits\" section in the Regex docs"$'\n'
    done
done <<'LIMITS'
limit|match_limit
depth|match_limit_recursion
limit-options|match_limit
LIMITS

for entry in main:fast-path-fields literals:fast-path-literals appends:fast-path-appends; do
    pair 0 "${entry#*:}" fast-paths "NativeBinaryFastPaths.${entry%%:*}"
    expect_bytes "$stderr" ''
    expect_bytes beam.err ''
done

jq -er 'keys[]' "$paths" >keys || exit
while IFS= read -r app; do
    name=$app
    if [[ $name == small-codec ]]; then name=binary-codec; fi
    evidence=$(artifact "$app" evidence) || exit
    jq -e --arg name "$name" '
        def oneof($names): $names | index($name) != null;
        def prefix($prefix): $name | startswith($prefix);
        def flag($cap): .capabilities | has($cap);
        (oneof(["float-text", "regex-dynamic-floats"])) as $float |
        (oneof(["regex-limits", "regex-stacks"])) as $regex_errors |
        ([if oneof(["binary-codec", "slice-large", "slice-expressions", "wide-integers", "construction",
              "bit-population", "encoding", "grapheme-big", "grapheme-clip", "binary-part-errors",
              "regex-options-invalid", "regex-dynamic-values", "float-text"]) then "ibig" else empty end,
          if prefix("grapheme") then "unicode-segmentation" else empty end,
          if prefix("regex") then "pcre2" else empty end,
          if $float then "otp-ryu" else empty end]) as $deps |
        if prefix("fast-path") then .dependencies == ["ibig"] else
        .dependencies == $deps and
        flag("float-formatting") == $float and
        flag("unicode-grapheme") == prefix("grapheme") and
        flag("regex") == prefix("regex") and
        flag("regex-captures") == (prefix("regex-captures") or prefix("regex-options") or $regex_errors) and
        flag("regex-run-options") == (prefix("regex-options") or $regex_errors) and
        flag("regex-compile") == (prefix("regex-dynamic") or prefix("regex-replace") or $name == "regex-stacks") and
        flag("regex-replace") == (prefix("regex-replace") or $regex_errors) and
        flag("regex-replace-callback") == oneof(["regex-replace-callback", "regex-stacks"]) and
        flag("binary-part") == (prefix("binary-part") or oneof(["grapheme-clip", "construction"])) and
        flag("bit-segments") == (
            oneof(["regex-captures", "regex-dynamic", "regex-dynamic-values", "regex-dynamic-floats", "regex-replace-callback", "regex-stacks"]) or
            ((oneof(["invalid-text", "grapheme-big", "grapheme-clip", "calendar", "binary-search", "binary-part-errors",
                     "trim-empty-pattern"]) | not) and (prefix("chardata") | not) and (prefix("regex") | not))) and
        flag("binary-slices") == oneof(["binary-codec", "slices", "slice-large", "slice-expressions", "pinned-prefixes",
            "bit-slices", "bit-order", "construction", "bit-population", "grapheme-slices", "regex-captures", "binary-part",
            "binary-part-buffer", "word-sigil", "trim-edges"]) and
        flag("bitstring-slices") == oneof(["binary-codec", "bit-slices", "bit-order", "pinned-prefixes", "bit-population",
            "binary-part-buffer"]) and
        flag("decoded-bit-segments") == oneof(["decoded-segments", "float-text"]) and
        flag("bit-construction") == (
            oneof(["binary-codec", "regex-dynamic", "regex-dynamic-values", "regex-dynamic-floats",
                "regex-replace-callback", "regex-stacks", "pinned-prefixes", "word-sigil", "word-sigil-charlists",
                "trim-edges", "float-text", "bit-population", "bit-bindings", "bit-construction-order",
                "binary-part-buffer"]) or
            prefix("construction") or prefix("encoding")) and
        flag("encoded-bit-segments") == prefix("encoding") and
        flag("utf8-chardata") == (prefix("chardata") or oneof(["regex-dynamic-values", "regex-dynamic-result", "word-sigil-charlists"])) and
        flag("variable-integer-segments") == oneof(["wide-integers", "construction"]) and
        flag("split-words") == prefix("word-sigil") and
        flag("trim-whitespace") == ($name == "trim-edges") and
        flag("trim-pattern") == prefix("trim-") and
        flag("map-list") == ($name == "word-sigil-charlists") and
        (if $name == "binary-part-buffer" then flag("binary-copy") else true end) and
        (if $name == "binary-codec" then flag("tail-loop") and flag("with") and flag("bit-writer") else true end) and
        (if $name == "grapheme-clip" then flag("tail-loop") and flag("grapheme-slices") and flag("integer-parsing") else true end)
        end
    ' "$evidence/reachability.json" >/dev/null || die "unexpected bitstring dependency graph for $app"
done <keys

printf 'Bitstring integer fields, binary slices, and byte checks passed\n'
