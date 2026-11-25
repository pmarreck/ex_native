import json
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile


def run(*args, root, env, status=0):
    result = subprocess.run(args, cwd=root, env=env, capture_output=True, timeout=30)
    assert result.returncode == status, result.stderr.decode(errors="replace")
    return result


def check(source, paths, root, env):
    prefix = b"true\ntrue\n5\n-1234\nbit mismatch\nbit mismatch\n-9223372036854775808\n"
    for args, decoded in [((), b"0\n"), (("A",), b"65\n"), (("AB",), b"2\n266\n0\n"),
                          (("ABC",), b"binary mismatch\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeBitFields.main()", "--", *args, root=root, env=env).stdout
        assert oracle == prefix + decoded, (args, oracle)
        if paths:
            assert run(paths["segments"]["executable"], *args, root=root, env=env).stdout == oracle

    widths = run("elixir", "-r", source, "-e", "NativeBitFields.widths()", root=root, env=env).stdout
    assert widths == b"true\n" * (17 * 8 * 2 * 2), widths
    if paths:
        assert run(paths["widths"]["executable"], root=root, env=env).stdout == widths


def check_raw_bytes(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeRawBytes.main()", root=root, env=env)
    assert oracle.stdout == b"128\ntrue\nfalse\n3\n24\n1\n3\nA\x00B\n", oracle.stdout
    invalid_text = run("elixir", "-r", source, "-e", "NativeRawBytes.invalid_text()", root=root, env=env, status=1)
    assert invalid_text.stdout == b"before\n" and b"(ArgumentError) argument error" in invalid_text.stderr
    if paths:
        assert run(paths["raw-bytes"]["executable"], root=root, env=env).stdout == oracle.stdout
        native_error = run(paths["invalid-text"]["executable"], root=root, env=env, status=1)
        assert native_error.stdout == invalid_text.stdout
        assert b"(ArgumentError) argument error" in native_error.stderr


def check_slices(source, paths, root, env):
    cases = [((), b"empty\n"), (("xyz",), b"120\nyz\n"), (("a",), b"97\n\n")]
    suffix = b"AB\n16\nAB\n67\nD\n\n66\n\n" + b"size mismatch\n" * 3 + b"AB\nsize mismatch\n"
    suffix += b"AB\nunit mismatch\n\n"
    for args, taken in cases:
        oracle = run("elixir", "-r", source, "-e", "NativeBitSlices.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == b"ABC\ntrue\n65\nBC\n" + taken + suffix, (args, oracle.stdout)
        if paths:
            assert run(paths["slices"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    oracle = run("elixir", "-r", source, "-e", "NativeBitSlices.edge_sizes()", root=root, env=env)
    assert oracle.stdout == b"AB\nsize mismatch\nsize mismatch\n"
    if paths:
        assert run(paths["slice-large"]["executable"], root=root, env=env).stdout == oracle.stdout
    prefix = b"ABC\nsize mismatch\nABC\nsize mismatch\n"
    for args, pinned in [((), b"AB\n"), (("2",), b"size mismatch\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeBitSlices.size_expressions()", "--", *args, root=root, env=env)
        assert oracle.stdout == prefix + pinned, (args, oracle.stdout)
        if paths:
            assert run(paths["slice-expressions"]["executable"], *args, root=root, env=env).stdout == oracle.stdout

    for args in [(), ("",), ("needle with more bytes",)]:
        oracle = run("elixir", "-r", source, "-e", "NativeBitSlices.pinned_prefixes()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == b"rest\nrest\nmiss\nmiss\n2\nmiss\n0\nmiss\n", oracle.stdout
        if paths:
            native = run(paths["pinned-prefixes"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (args, native.stderr)


def check_binary_part(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeBitSlices.parts()", root=root, env=env)
    assert oracle.stdout == b"input\nstart\nlength\nBC\nBC\ntrue\ntrue\nmatched\nguard_mismatch\nguard_mismatch\n67\n"
    if paths:
        assert run(paths["binary-part"]["executable"], root=root, env=env).stdout == oracle.stdout

    for label, argument in [
        ("length", "3rd"), ("position", "2nd"), ("negative", "2nd"),
        ("pair-position", None), ("pair-length", "2nd"), ("wide-position", None),
        ("wide-negative", "2nd"), ("wide-length", "3rd"), ("minimum-length", "3rd"),
    ]:
        if argument is None:
            message = b"** (ArgumentError) argument error\n"
        else:
            message = f"** (ArgumentError) errors were found at the given arguments:\n\n  * {argument} argument: out of range\n\n".encode()
        oracle = run("elixir", "-r", source, "-e", "NativeBitSlices.invalid_part()", "--", label,
                     root=root, env=env, status=1)
        assert oracle.stdout == b"" and message in oracle.stderr, (label, oracle.stderr)
        if paths:
            native = run(paths["binary-part-errors"]["executable"], label, root=root, env=env, status=1)
            assert native.stdout == oracle.stdout and native.stderr == message, (label, native.stderr)


def check_wide_integers(source, paths, root, env):
    prefix = b"true\n" * 4 + b"18364758544493064720\n15762207071530121241413\n-15762207071530121241413\n"
    prefix += b"0\n-1\nmismatch\nmismatch\n"
    native_endian = str(int.from_bytes(b"AB", sys.byteorder)).encode() + b"\n"
    for args, decoded in [((), b"not two bytes\n"), (("AB",), native_endian)]:
        oracle = run("elixir", "-r", source, "-e", "NativeWideBitIntegers.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == prefix + decoded, (args, oracle.stdout)
        if paths:
            assert run(paths["wide-integers"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    oracle = run("elixir", "-r", source, "-e", "NativeWideBitIntegers.skip()", root=root, env=env)
    assert oracle.stdout == b"wide match\n"
    if paths:
        assert run(paths["wide-wildcard"]["executable"], root=root, env=env).stdout == oracle.stdout


def check_bitstring_slices(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeBitstringSlices.main()", root=root, env=env)
    expected = (
        b"false\ntrue\n3\n1\nfalse\ntrue\ntrue\n16\nfalse\nB\n"
        b"true\ntrue\n8\n1\ntrue\nfalse\nfalse\n3\ntrue\nother tail\n"
        b"true\ntrue\n0\n0\nfalse\nfalse\nfalse\n1\nfalse\none bit\n"
        b"size mismatch\ntrue\ntrue\ntrue\n"
    )
    assert oracle.stdout == expected, oracle.stdout
    if paths:
        assert run(paths["bit-slices"]["executable"], root=root, env=env).stdout == oracle.stdout

    terms = ["", "0", "1", "1111110", "1111111", "00000000", "10000000", "1101100101",
             "1101100101", "1101100101000000", "1101100101000000", "1101100110"]
    expected_order = b"".join(
        b"less\n" if left < right else b"greater\n" if left > right else b"equal\n"
        for left in terms for right in terms
    ) + b"true\ntrue\n"
    order = run("elixir", "-r", source, "-e", "NativeBitstringSlices.ordering()", root=root, env=env)
    assert order.stdout == expected_order, order.stdout
    if paths:
        assert run(paths["bit-order"]["executable"], root=root, env=env).stdout == order.stdout


def check_decoded_segments(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeDecodedSegments.main()", root=root, env=env)
    expected = (
        b"233\n119070\n128161\n0\n" + b"bad utf8\n" * 3
        + b"65536\nbad utf16\nbad utf16\n1114111\nbad utf32\nbad utf32\n"
        + b"true\n" * 5 + b"bad float\n" * 4
    )
    assert oracle.stdout == expected, oracle.stdout
    if paths:
        assert run(paths["decoded-segments"]["executable"], root=root, env=env).stdout == oracle.stdout


def check_construction(source, paths, root, env):
    for args, decoded in [((), b"55\nAB\n"), (("A",), b"-9\nA\n"), (("",), b"-9\n\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeBitConstruction.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == decoded + b"true\n" * 8, (args, oracle.stdout)
        if paths:
            assert run(paths["construction"]["executable"], *args, root=root, env=env).stdout == oracle.stdout

    for entry, name, before, kind, detail in [
        ("negative", "construction-negative", b"value\nsize\n", b"integer", b"expected a non-negative integer as size but got: -1"),
        ("short", "construction-short", b"", b"binary", b'the value "A" is shorter than the size of the segment'),
        ("invalid_unit", "construction-unit", b"", b"binary", b"the size of the value <<3::size(2)>> is not a multiple of the unit for the segment"),
    ]:
        oracle = run("elixir", "-r", source, "-e", f"NativeBitConstruction.{entry}()", root=root, env=env, status=1)
        message = b"** (ArgumentError) construction of binary failed: segment 1 of type '" + kind + b"': " + detail + b"\n"
        assert oracle.stdout == before and oracle.stderr.startswith(message), oracle.stderr
        if paths:
            native = run(paths[name]["executable"], root=root, env=env, status=1)
            assert native.stdout == oracle.stdout and native.stderr == message


def check_population(source, paths, root, env):
    large = 123_456_789_012_345_678_901
    bits = f"{0xF0FCB7:024b}"[3:]
    observations = [count for width in range(18)
                    for count in (bits[:width].count("1"), -bits[:width].count("1"))]
    for text in ["", "abc", "café🍊", "0123456789ABCDEF9876543210"]:
        count = sum(byte.bit_count() for byte in text.encode())
        values = [count, large, count + 4 - large, count + large, *observations]
        expected = "".join(f"{value}\n" for value in values).encode()
        beam = run("elixir", "-r", source, "-e", "NativePopulationFold.main()", "--", text, root=root, env=env)
        assert beam.stdout == expected and beam.stderr == b"", beam
        if paths:
            native = run(paths["bit-population"]["executable"], text, root=root, env=env)
            assert native.stdout == expected and native.stderr == b"", native
    if paths:
        evidence = Path(paths["bit-population"]["evidence"])
        reach = json.loads((evidence / "reachability.json").read_text())
        assert "NativePopulationFold.count/2" in reach["capabilities"]["bit-population-count"]
        assert "NativePopulationFold.signed_count/2" in reach["capabilities"]["tail-loop"]
        assert ".bit_view().count_ones()" in (evidence / "main.rs").read_text()


def check_encoding(source, paths, root, env):
    for args in [(), ("float",)]:
        oracle = run("elixir", "-r", source, "-e", "NativeBitEncoding.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == b"true\n" * 8, (args, oracle.stdout)
        if paths:
            assert run(paths["encoding"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    for entry, name, kind, detail in [
        ("invalid_float", "encoding-width", b"float", b"expected one of the supported sizes 16, 32, or 64 but got: 8"),
        ("invalid_scalar", "encoding-scalar", b"utf8", b"expected a non-negative integer encodable as utf8 but got: 55296"),
    ]:
        oracle = run("elixir", "-r", source, "-e", f"NativeBitEncoding.{entry}()", root=root, env=env, status=1)
        message = b"** (ArgumentError) construction of binary failed: segment 1 of type '" + kind + b"': " + detail + b"\n"
        assert not oracle.stdout and oracle.stderr.startswith(message), oracle.stderr
        if paths:
            native = run(paths[name]["executable"], root=root, env=env, status=1)
            assert native.stdout == oracle.stdout and native.stderr == message


def check_chardata(source, paths, root, env):
    body = "code points é\ncafé/€\none\ntwo\none\\ntwo\nraw\\n\ntrue\ntrue\n"
    for args, text in [((), "café💡"), (("e\u0301",), "e\u0301")]:
        oracle = run("elixir", "-r", source, "-e", "NativeChardata.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == (f"{len(text)}\n{text}\n" + body + "".join(args) + "\ntrue\n").encode()
        if paths:
            assert run(paths["chardata"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    for entry, name, before, message in [
        ("bad_list", "chardata-list", b"", b"** (UnicodeConversionError) invalid code point 55296\n"),
        ("bad_binary", "chardata-binary", b"", b"** (UnicodeConversionError) incomplete encoding starting at <<226, 130>>\n"),
        ("bad_puts", "chardata-puts", b"before\n", b"** (ArgumentError) argument error\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", f"NativeChardata.{entry}()", root=root, env=env, status=1)
        assert oracle.stdout == before and oracle.stderr.startswith(message), oracle.stderr
        if paths:
            native = run(paths[name]["executable"], root=root, env=env, status=1)
            assert native.stdout == oracle.stdout and native.stderr == message
    for argument, detail in [
        ("later-binary", b"invalid encoding starting at <<255>>"),
        ("interrupted", b"invalid encoding starting at <<226>>"),
        ("invalid-continuation", b"invalid encoding starting at <<226>>"),
        ("incomplete", b"incomplete encoding starting at <<226, 130>>"),
        ("after-split", b"invalid encoding starting at <<255, 97>>"),
    ]:
        message = b"** (UnicodeConversionError) " + detail + b"\n"
        oracle = run("elixir", "-r", source, "-e", "NativeChardata.invalid_segments()", "--", argument,
                     root=root, env=env, status=1)
        assert oracle.stdout == b"" and oracle.stderr.startswith(message), oracle.stderr
        if paths:
            actual = run(paths["chardata-invalid-segments"]["executable"], argument, root=root, env=env, status=1)
            assert actual.stdout == b"" and actual.stderr == message, actual.stderr
    calendar = run("elixir", "-r", source, "-e", "NativeChardata.calendar()", root=root, env=env)
    assert calendar.stdout == b"2024\n2\n29\n12\n123456\n6\n29\n56\nEtc/UTC\n0\n"
    if paths:
        assert run(paths["calendar"]["executable"], root=root, env=env).stdout == calendar.stdout


def check_graphemes(source, paths, root, env):
    unicode_version = run("elixir", "-e", "IO.inspect(:unicode_util.spec_version())", root=root, env=env)
    assert unicode_version.stdout == b"{16, 0}\n"
    suffix = b"0\n1\n1\n1\n1\n1\n2\n2\n2\n1\n"
    for args, prefix in [((), b"1\n3\n"), (("abc",), b"3\n3\n"), (("🇺🇸",), b"1\n8\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeGraphemes.main()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == prefix + suffix, (args, oracle.stdout)
        if paths:
            assert run(paths["graphemes"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    oracle = run("elixir", "-r", source, "-e", "NativeGraphemes.big()", root=root, env=env)
    assert oracle.stdout == b"9223372036854775810\n"
    if paths:
        assert run(paths["grapheme-big"]["executable"], root=root, env=env).stdout == oracle.stdout
    for args, slices in [
        ((), b"2\ntrue\n3\n1\ntrue\n1\n"),
        (("",), b"0\ntrue\nempty\ntrue\nempty last\n"),
        (("🇺🇸a",), b"2\ntrue\n8\n1\ntrue\n1\n"),
        (("e" + "\u0301" * 1024 + "Z",), b"2\ntrue\n2049\n1\ntrue\n1\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeGraphemes.slices()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == slices + b"true\ntrue\n", (args, oracle.stdout)
        if paths:
            assert run(paths["grapheme-slices"]["executable"], *args, root=root, env=env).stdout == oracle.stdout


def check_regex(source, paths, root, env):
    version = run("elixir", "-e", "IO.puts(:re.version())", root=root, env=env)
    assert version.stdout == b"10.47 2025-10-21\n"
    for args, decision in [((), b"true"), (("word-word",), b"true"), (("word-other",), b"false")]:
        oracle = run("elixir", "-r", source, "-e", "NativeRegexFixture.main()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == decision + b"\n" + b"true\n" * 7 + b"false\ntrue\n", oracle.stdout
        if paths:
            native = run(paths["regex"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout

    for args, result in [((), b"missing_optional"), (("xabc!",), b"all_captured"), (("x!",), b"no_match")]:
        oracle = run("elixir", "-r", source, "-e", "NativeRegexFixture.captures()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == result + b"\ntrue\ntrue\ntrue\n", (args, oracle.stdout)
        if paths:
            native = run(paths["regex-captures"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout

    for entry, name in [("invalid", "regex-invalid"), ("invalid_capture", "regex-captures-invalid")]:
        oracle = run("elixir", "-r", source, "-e", f"NativeRegexFixture.{entry}()", root=root, env=env, status=1)
        message = b"** (ArgumentError) argument error\n"
        assert message in oracle.stderr, oracle.stderr
        if paths:
            native = run(paths[name]["executable"], root=root, env=env, status=1)
            assert native.stdout == oracle.stdout and native.stderr == message

    options = run("elixir", "-r", source, "-e", "NativeRegexFixture.capture_options()", root=root, env=env)
    assert options.stdout == b"true\n" * 5 + b"pattern\nsubject\noffset\nsecond offset\ntrue\n"
    if paths:
        assert run(paths["regex-options"]["executable"], root=root, env=env).stdout == options.stdout
    for args, diagnostic in [
        ((), b"argument error"), (("beyond",), b"argument error"), (("largest",), b"argument error"),
        (("negative",), b"errors were found at the given arguments:\n\n  * 3rd argument: invalid options"),
        (("wide",), b"errors were found at the given arguments:\n\n  * 3rd argument: invalid options"),
        (("large",), b"errors were found at the given arguments:\n\n  * 3rd argument: invalid options"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeRegexFixture.invalid_offset()", "--", *args,
                     root=root, env=env, status=1)
        message = b"** (ArgumentError) " + diagnostic + b"\n"
        assert oracle.stdout == b"" and message in oracle.stderr, (args, oracle.stderr)
        if paths:
            native = run(paths["regex-options-invalid"]["executable"], *args, root=root, env=env, status=1)
            assert native.stdout == oracle.stdout and native.stderr == message

    named = run("elixir", "-r", source, "-e", "NativeRegexFixture.named_selection()", root=root, env=env)
    assert named.stdout == b"true\n" * 7, named.stdout
    if paths:
        assert run(paths["regex-options-named"]["executable"], root=root, env=env).stdout == named.stdout
        duplicate = run(paths["regex-options-duplicates"]["executable"], root=root, env=env, status=1)
        assert duplicate.stdout == b""
        assert duplicate.stderr == b"** (ArgumentError) native named capture selection requires distinct group names\n"

    named_maps = run("elixir", "-r", source, "-e", "NativeRegexFixture.named_maps()", root=root, env=env)
    assert named_maps.stdout == b"true\n" * 5, named_maps.stdout
    if paths:
        assert run(paths["regex-options-named-maps"]["executable"], root=root, env=env).stdout == named_maps.stdout

    for args, matched in [((), b"true\n"), (("item",), b"false\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeRegexFixture.dynamic_compile()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == b"source\ntrue\ntrue\n" + matched + b"false\n" + matched + b"false\n" + b"true\n" * 5 + matched
        if paths:
            assert run(paths["regex-dynamic"]["executable"], *args, root=root, env=env).stdout == oracle.stdout

    for args, reason in [
        ((), b"missing closing parenthesis at position 1"),
        (("*one",), b"quantifier does not follow a repeatable item at position 1"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeRegexFixture.invalid_dynamic_compile()", "--", *args,
                     root=root, env=env, status=1)
        message = b"** (Regex.CompileError) " + reason + b"\n"
        assert oracle.stdout == b"" and message in oracle.stderr, (args, oracle.stderr)
        if paths:
            native = run(paths["regex-dynamic-invalid"]["executable"], *args, root=root, env=env, status=1)
            assert native.stdout == oracle.stdout and native.stderr == message

    for mode, value in [
        ("atom", "café"), ("nil", ""), ("integer", "-123456789012345678901234567890"),
        ("list", "β_word"), ("text", "text"), ("record", "label_foo"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeRegexFixture.dynamic_values()", "--", mode,
                     root=root, env=env)
        callback = "converting label\n" if mode == "record" else ""
        expected = f"interpolating\n{callback}^{value}$\n{callback}value={value}\n{callback}true\n".encode()
        assert oracle.stdout == expected, (mode, oracle.stdout)
        if paths:
            native = run(paths["regex-dynamic-values"]["executable"], mode, root=root, env=env)
            assert native.stdout == expected and native.stderr == b"", (mode, native.stderr)

    missing = run("elixir", "-r", source, "-e", "NativeRegexFixture.missing_conversion()",
                  root=root, env=env, status=1)
    assert b"Protocol.UndefinedError" in missing.stderr and b"String.Chars" in missing.stderr
    if paths:
        missing = run("exn", "check", source, "--entry", "NativeRegexFixture.missing_conversion/0",
                      "--native", root=root, env=env, status=1)
        assert b"error[EXN-PROTOCOL]" in missing.stderr and b"NativeInterpolationMissing" in missing.stderr
        evidence = Path(paths["regex-dynamic-values"]["evidence"]) / "reachability.json"
        report = json.loads(evidence.read_text())
        assert "String.Chars.NativeInterpolationLabel.to_string/1" in report["functions"]

    for args, wanted in [
        ((), b"word\ntrue\n"),
        (("item",), b"item\nfalse\n"),
        (("(",), b"missing closing parenthesis\n1\n"),
        (("é(",), b"missing closing parenthesis\n3\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeRegexFixture.compile_result()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == b"compile input\n" + wanted, (args, oracle.stdout)
        if paths:
            native = run(paths["regex-dynamic-result"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (args, native.stderr)

    oracle = run("elixir", "-r", source, "-e", "NativeRegexFixture.bytes_only()", root=root, env=env)
    assert oracle.stdout == b"true\n"
    if paths:
        assert run(paths["binary-search"]["executable"], root=root, env=env).stdout == oracle.stdout
        plain = Path(paths["binary-search"]["evidence"]) / "main.rs"
        assert "pcre2_compile_8" not in plain.read_text()
        regex = Path(paths["regex"]["evidence"]) / "main.rs"
        regex_source = regex.read_text()
        assert "pcre2_compile_8" in regex_source and "re_exported_pattern" not in regex_source
        dynamic = run("readelf", "-d", paths["regex"]["executable"], root=root, env=env)
        assert b"NEEDED" not in dynamic.stdout


def check_word_sigil(source, paths, root, env):
    separators = "\t\n\v\f\r \u0085\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2008\u2009\u200A\u2028\u2029\u205F\u3000"
    all_words = [f"w{index}" for index in range(len(separators) + 1)]
    all_spaces = "".join(word + gap for word, gap in zip(all_words, separators)) + all_words[-1]
    for args, words in [((), ["café", "tea"]), (("",), []), ((all_spaces,), all_words)]:
        words = ["head", *words, "tail"]
        expected = (str(len(words)) + "\n" + "\n".join(words) + "\n").encode() + b"true\n" * 4
        oracle = run("elixir", "-r", source, "-e", "NativeChardata.word_sigil()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == expected and oracle.stderr == b"", (args, oracle.stdout, oracle.stderr)
        if paths:
            native = run(paths["word-sigil"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (args, native.stderr)

    for args, text, words in [((), "50 é", ["50", "é"]), (("β\u2009tea",), "β\u2009tea", ["β", "tea"])]:
        words = ["head", *words, "tail"]
        expected = f"{len(words)}\n" + "\n".join(words)
        expected += f"\ntrue\nmapper\nitems\na\nb\na{text}\nb{text}\n{len(args)}\n"
        oracle = run("elixir", "-r", source, "-e", "NativeChardata.word_sigil_charlists()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == expected.encode() and oracle.stderr == b"", (args, oracle.stdout, oracle.stderr)
        if paths:
            native = run(paths["word-sigil-charlists"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (args, native.stderr)


def check_trim(source, paths, root, env):
    for args, text, edges in [((), "café", b"true\n"), (("界",), "界", b"true\n"), (("",), "", b"false\n")]:
        expected = (text + "\n").encode() + edges * 2 + b"true\n" * 12
        oracle = run("elixir", "-r", source, "-e", "NativeChardata.trim_edges()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == expected and oracle.stderr == b"", (args, oracle.stdout, oracle.stderr)
        if paths:
            native = run(paths["trim-edges"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (args, native.stderr)

    error = b"** (ArgumentError) cannot use an empty string as the match to replace"
    oracle = run("elixir", "-r", source, "-e", "NativeChardata.trim_empty_pattern()", root=root, env=env, status=1)
    assert oracle.stdout == b"" and oracle.stderr.splitlines()[0] == error
    if paths:
        native = run(paths["trim-empty-pattern"]["executable"], root=root, env=env, status=1)
        assert native.stdout == b"" and native.stderr.splitlines()[0] == oracle.stderr.splitlines()[0]


def check_codec(source, paths, root, env):
    limit = "x" * 65_535
    cases = [
        ((), b"14\n17\nhello\n"),
        (("roundtrip", ""), b"9\n17\n\n"),
        (("roundtrip", "café"), "14\n17\ncafé\n".encode()),
        (("roundtrip", limit), b"65544\n17\n" + limit.encode() + b"\n"),
        (("roundtrip", limit + "x"), b"outside_packet_limits\n"),
        (("checksum",), b"bad_checksum\n"),
        (("truncated",), b"bad_frame\n"),
        (("version",), b"bad_version\n"),
        (("padding",), b"bad_frame\n"),
        (("flags",), b"outside_packet_limits\n"),
        (("raw",), b"raw bytes preserved\n"),
        (("vector",), b"true\n"),
    ]
    for args, expected in cases:
        oracle = run("elixir", "-r", source, "-e", "ExNativeBinaryCodec.main()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == expected and oracle.stderr == b"", (args[:1], len(oracle.stdout), oracle.stderr)
        if paths:
            for name in ("binary-codec", "small-codec"):
                native = run(paths[name]["executable"], *args, root=root, env=env)
                assert native.stdout == oracle.stdout and native.stderr == b"", (name, args[:1], len(native.stdout), native.stderr)
    if paths:
        ordinary = Path(paths["binary-codec"]["executable"])
        small = Path(paths["small-codec"]["executable"])
        assert small.stat().st_size * 2 < ordinary.stat().st_size
        elf = run("readelf", "-l", "-d", small, root=root, env=env).stdout
        assert b"INTERP" not in elf and b"(NEEDED)" not in elf, elf
        evidence = Path(paths["small-codec"]["evidence"])
        assert 'panic = "immediate-abort"' in (evidence / "Cargo.toml").read_text()
        events = [json.loads(line) for line in (evidence / "cargo-build.jsonl").read_text().splitlines()]
        crates = {event["target"]["name"] for event in events if event["reason"] == "compiler-artifact"}
        assert {"exnative-application", "ibig"} <= crates
        assert not {"core", "alloc", "std", "panic_abort"} & crates, crates


def check_clip(source, paths, root, env):
    family = "é👨‍👩‍👧‍👦🇺🇸"
    extended = "a" + "\u0301" * 512
    for args, expected in [
        ((), "á👩‍🔬\n".encode()),
        (("3", family + "Z"), (family + "\n").encode()),
        (("1", extended + "Z"), (extended + "\n").encode()),
        (("1", "\r\nline"), b"\r\n\n"),
        (("0", "ignored"), b"\n"),
        (("-20", "ignored"), b"\n"),
        (("999999999999999999999999999", "👩‍🔬!"), "👩‍🔬!\n".encode()),
        (("raw",), b"true\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "ExNativeGraphemeClip.main()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == expected and oracle.stderr == b"", (args[:1], oracle.stderr)
        if paths:
            native = run(paths["grapheme-clip"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (args[:1], native.stderr)


def check_float_text(source, paths, root, env):
    edges = [0, 1 << 63, 0x3FF0000000000000, 0x7FF0000000000000, 0x7FF8000000000000,
             1, 0xFFFFFFFFFFFFF, 0x10000000000000, 0x7FEFFFFFFFFFFFFF, 0xFFEFFFFFFFFFFFFF]
    random_bits = random.Random(816)
    corpus = [f"{bits:016x}" for bits in edges + [random_bits.getrandbits(64) for _ in range(2048)]]
    oracle = run("elixir", "-r", source, "-e", "NativeFloatText.main()", "--", *corpus, root=root, env=env)
    assert oracle.stderr == b""
    lines = oracle.stdout.splitlines()
    assert lines[:8] == [b"0.0", b"0.0", b"-0.0", b"-0.0", b"1.0", b"1", b"invalid", b"invalid"]
    assert len(lines) == sum(1 if (int(bits, 16) >> 52) & 0x7FF == 0x7FF else 2 for bits in corpus)
    if paths:
        native = run(paths["float-text"]["executable"], *corpus, root=root, env=env)
        assert native.stdout == oracle.stdout and native.stderr == b""

    for args, expected in [((), b"^-0.0$\n"), (("integer",), b"^42$\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeFloatText.regex()", "--", *args, root=root, env=env)
        assert oracle.stdout == expected and oracle.stderr == b""
        if paths:
            native = run(paths["regex-dynamic-floats"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b""


def check_regex_replace(source, paths, root, env):
    elixir = ["elixir", "-r", source, "-e", "NativeRegexReplace.main()", "--"]
    native = [paths["regex-replace"]["executable"]] if paths else None
    for args, expected in [
        (("rpn", "1 2 \\ discard these\n3 +\n\\ another\n4\n\\ trailing"), b"1 2 \n3 +\n\n4\n\\ trailing\n"),
        (("rpn", "1 2 +\n"), b"1 2 +\n\n"),
        (("rpn", ""), b"\n"),
        (("plain", "(a)?b", "b ab b", r"[\1|\g{0}|\99]"), b"[|b|] [a|ab|] [|b|]\n"),
        (("plain", "(a)", "a_a", r"\\\g{1}\x"), b"\\a\\x_\\a\\x\n"),
        (("plain", "a*", "baab", "X"), b"XbXXbX\n"),
        (("plain", "(?:|a)", "ab", "X"), b"XXXbX\n"),
        (("plain", r"\b|a", "xa ay a", "x"), b"xxxx xxyx xxx\n"),
        (("plain", "^|$", "", "X"), b"X\n"),
        (("plain", "(?=z)", "abczz", "!"), b"abc!z!z\n"),
        (("plain", "(*CRLF)a*", "\r\nb\r\n", "X"), b"X\r\nXbX\r\nX\n"),
        (("unicode", "", "café🙂", "|"), "|c|a|f|é|🙂|\n".encode()),
        (("unicode", "(?=é)|é", "xééy", "?"), b"x????y\n"),
        (("plain", "q", "abc", r"\g{broken}"), b"abc\n"),
        (("plain", "a", "abc", r"\g{"), b"\\g{bc\n"),
        (("first-template", "ab-ab"), b"[b]-ab\n"),
    ]:
        oracle = run(*elixir, *args, root=root, env=env)
        assert oracle.stdout == expected and oracle.stderr == b"", (args, oracle)
        if native:
            actual = run(*native, *args, root=root, env=env)
            assert actual.stdout == expected and actual.stderr == b"", (args, actual)

    match_error = b"** (MatchError) no match of right hand side value:\n\n    "
    commands = [elixir, native] if native else [elixir]
    for replacement, message in [
        (r"\g{broken}", match_error + b'{[], "broken}"}\n\n'),
        (r"\g{12broken}", match_error + b'{~c"12", "broken}"}\n\n'),
        (r"\g{}", b"** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a textual representation of an integer\n"),
    ]:
        for command in commands:
            failed = run(*command, "plain", "a", "abc", replacement, root=root, env=env, status=1)
            assert failed.stdout == b"" and failed.stderr.startswith(message), failed.stderr


def check_regex_callbacks(source, paths, root, env):
    elixir = ["elixir", "-r", source, "-e", "NativeRegexReplace.callbacks()", "--"]
    native = [paths["regex-replace-callback"]["executable"]] if paths else None
    tail = " " + "a" * 60 + "c"
    for args, expected in [
        (("callback", "b ab b"), b"b\nab\nb\n[|!] [a|!] [|!]\n"),
        (("first-callback", "b ab b"), b"b\n[] ab b\n"),
        (("zero-arity", "é"), "|é|\n".encode()),
        (("no-match", "abc"), b"abc\n"),
        (("limit-first", "b" + tail), ("replacement called\nx" + tail + "\n").encode()),
    ]:
        oracle = run(*elixir, *args, root=root, env=env)
        assert oracle.stdout == expected and oracle.stderr == b"", (args, oracle)
        if native:
            actual = run(*native, *args, root=root, env=env)
            assert actual.stdout == expected and actual.stderr == b"", (args, actual)

    commands = [elixir, native] if native else [elixir]
    for mode, pattern, reason in [
        ("limit", "~r/(*LIMIT_MATCH=6)b|(a+)+$/", "match_limit"),
        ("depth", "~r/(*LIMIT_DEPTH=1)(a+)+$/i", "match_limit_recursion"),
        ("limit-options", 'Regex.compile!("(*LIMIT_MATCH=1)(a+)+$", [:unicode])', "match_limit"),
    ]:
        message = (
            f'** (SystemLimitError) regex {pattern} could not complete the match because it '
            f'reached :{reason}, see the "Match limits" section in the Regex docs'
        ).encode()
        for command in commands:
            result = run(*command, mode, "b" + tail, root=root, env=env, status=1)
            assert result.stdout == b"" and result.stderr.splitlines()[0] == message, result


def check_graphs(paths):
    for name, app in paths.items():
        if name == "small-codec":
            name = "binary-codec"
        report = json.loads((Path(app["evidence"]) / "reachability.json").read_text())
        expected_deps = ["ibig"] if name in {"binary-codec", "slice-large", "slice-expressions", "wide-integers", "construction", "bit-population", "encoding", "grapheme-big", "grapheme-clip", "binary-part-errors", "regex-options-invalid", "regex-dynamic-values", "float-text"} else []
        if name.startswith("grapheme"):
            expected_deps.append("unicode-segmentation")
        if name.startswith("regex"):
            expected_deps.append("pcre2")
        has_float_text = name in {"float-text", "regex-dynamic-floats"}
        if has_float_text:
            expected_deps.append("otp-ryu")
        assert report["dependencies"] == expected_deps, (name, report["dependencies"], expected_deps)
        assert ("float-formatting" in report["capabilities"]) == has_float_text
        assert ("unicode-grapheme" in report["capabilities"]) == name.startswith("grapheme")
        assert ("regex" in report["capabilities"]) == name.startswith("regex")
        assert ("regex-captures" in report["capabilities"]) == name.startswith(("regex-captures", "regex-options"))
        assert ("regex-run-options" in report["capabilities"]) == name.startswith("regex-options")
        assert ("regex-compile" in report["capabilities"]) == (name.startswith("regex-dynamic") or name.startswith("regex-replace"))
        assert ("regex-replace" in report["capabilities"]) == name.startswith("regex-replace")
        assert ("regex-replace-callback" in report["capabilities"]) == (name == "regex-replace-callback")
        assert ("binary-part" in report["capabilities"]) == (name.startswith("binary-part") or name in {"grapheme-clip", "construction"})
        assert ("bit-segments" in report["capabilities"]) == (name in {"regex-captures", "regex-dynamic", "regex-dynamic-values", "regex-dynamic-floats", "regex-replace-callback"} or (name not in {"invalid-text", "grapheme-big", "grapheme-clip", "calendar", "binary-search", "binary-part-errors", "trim-empty-pattern"} and not name.startswith(("chardata", "regex")))), name
        assert ("binary-slices" in report["capabilities"]) == (name in {"binary-codec", "slices", "slice-large", "slice-expressions", "pinned-prefixes", "bit-slices", "bit-order", "construction", "bit-population", "grapheme-slices", "regex-captures", "binary-part", "word-sigil", "trim-edges"})
        assert ("bitstring-slices" in report["capabilities"]) == (name in {"binary-codec", "bit-slices", "bit-order", "pinned-prefixes", "bit-population"})
        assert ("decoded-bit-segments" in report["capabilities"]) == (name in {"decoded-segments", "float-text"})
        assert ("bit-construction" in report["capabilities"]) == (name in {"binary-codec", "regex-dynamic", "regex-dynamic-values", "regex-dynamic-floats", "regex-replace-callback", "pinned-prefixes", "word-sigil", "word-sigil-charlists", "trim-edges", "float-text", "bit-population"} or name.startswith(("construction", "encoding"))), name
        assert ("encoded-bit-segments" in report["capabilities"]) == name.startswith("encoding")
        assert ("utf8-chardata" in report["capabilities"]) == (name.startswith("chardata") or name in {"regex-dynamic-values", "regex-dynamic-result", "word-sigil-charlists"})
        assert ("variable-integer-segments" in report["capabilities"]) == (name in {"wide-integers", "construction"})
        assert ("split-words" in report["capabilities"]) == name.startswith("word-sigil")
        assert ("trim-whitespace" in report["capabilities"]) == (name == "trim-edges")
        assert ("trim-pattern" in report["capabilities"]) == name.startswith("trim-")
        assert ("map-list" in report["capabilities"]) == (name == "word-sigil-charlists")
        if name == "binary-codec":
            assert {"tail-loop", "with", "bit-writer"} <= report["capabilities"].keys()
        if name == "grapheme-clip":
            assert {"tail-loop", "grapheme-slices", "integer-parsing"} <= report["capabilities"].keys()


if __name__ == "__main__":
    fixtures = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    examples = Path(sys.argv[3]).resolve() if len(sys.argv) > 3 else fixtures.parents[1] / "examples"
    with tempfile.TemporaryDirectory(prefix="exnative-bit-segments-") as scratch:
        root = Path(scratch)
        env = {"PATH": os.environ["PATH"], "HOME": str(root), "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2"}
        check(fixtures / "segments.ex", paths, root, env)
        check_codec(examples / "binary-codec.ex", paths, root, env)
        check_clip(examples / "grapheme-clip.ex", paths, root, env)
        check_raw_bytes(fixtures / "raw-bytes.ex", paths, root, env)
        check_slices(fixtures / "slices.ex", paths, root, env)
        check_binary_part(fixtures / "slices.ex", paths, root, env)
        check_wide_integers(fixtures / "wide-integers.ex", paths, root, env)
        check_bitstring_slices(fixtures / "bit-slices.ex", paths, root, env)
        check_decoded_segments(fixtures / "decoded-segments.ex", paths, root, env)
        check_construction(fixtures / "construction.ex", paths, root, env)
        check_population(fixtures / "population.ex", paths, root, env)
        check_encoding(fixtures / "encoding.ex", paths, root, env)
        check_chardata(fixtures / "chardata.ex", paths, root, env)
        check_word_sigil(fixtures / "chardata.ex", paths, root, env)
        check_trim(fixtures / "chardata.ex", paths, root, env)
        check_graphemes(fixtures / "graphemes.ex", paths, root, env)
        check_regex(fixtures / "regex.ex", paths, root, env)
        check_regex_replace(fixtures / "regex-replace.ex", paths, root, env)
        check_regex_callbacks(fixtures / "regex-replace.ex", paths, root, env)
        check_float_text(fixtures / "float-text.ex", paths, root, env)
    if paths:
        check_graphs(paths)
    print("Bitstring integer fields, binary slices, and byte checks passed")
