import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def run(*args, root, env, error=None):
    result = subprocess.run(args, cwd=root, env=env, capture_output=True, timeout=30)
    assert result.returncode == (1 if error else 0), result.stderr.decode(errors="replace")
    if error:
        assert result.stderr.startswith(error), result.stderr
    return result.stdout


def check(source, paths, root, env):
    for args, selected in [((), b"0\nempty\n"), (("skip", "yes"), b"1\nyes\n"),
                           (("same", "same", "other", "last"), b"2\nother\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeComprehensions.main()", "--", *args, root=root, env=env)
        assert oracle == b"2\n5\n5\ntrue\n" + selected + b"true\n" * 4, (args, oracle)
        if paths:
            assert run(paths["comprehensions"]["executable"], *args, root=root, env=env) == oracle

    oracle = run("elixir", "-r", source, "-e", "NativeComprehensions.wide_ranges()", root=root, env=env)
    assert oracle == b"true\n" * 5
    if paths:
        assert run(paths["wide-ranges"]["executable"], root=root, env=env) == oracle


def check_binary_generators(source, paths, root, env):
    for args, matched in [((), b"true\n"), (("B0z",), b"false\n"), (("",), b"false\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeBinaryGenerators.main()", "--", *args, root=root, env=env)
        assert oracle == matched + b"true\n" * 3, (args, oracle)
        if paths:
            assert run(paths["binary-generators"]["executable"], *args, root=root, env=env) == oracle


def check_map_generators(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeComprehensions.maps()", root=root, env=env)
    assert oracle == b"map input\ntrue\n30\ntrue\ntrue\ntrue\n", oracle
    rejected = run("elixir", "-r", source, "-e", "NativeComprehensions.tagged_map()", root=root,
                   env=env, error=b"** (Protocol.UndefinedError) protocol Enumerable not implemented for :missing_enumerable")
    assert rejected == b""
    if paths:
        assert run(paths["map-generators"]["executable"], root=root, env=env) == oracle
        rejected = subprocess.run(
            ["exn", "check", source, "--native", "--entry", "NativeComprehensions.tagged_map/0",
             "--diagnostics", "json"], cwd=root, env=env, capture_output=True, timeout=30,
        )
        assert rejected.returncode == 1, rejected.stderr
        diagnostic = json.loads(rejected.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-PROTOCOL" and "__struct__" in diagnostic["message"]


def check_dynamic_generators(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeDynamicGenerators.main()", root=root, env=env)
    assert oracle == b"true\n" * 5, oracle
    if paths:
        assert run(paths["dynamic-generators"]["executable"], root=root, env=env) == oracle

    for width, output in [("4", b"2\n13\n5\n0\n"), ("5", b"2\n26\n23\n0\n"),
                          ("1", b"11\n1\n1\n0\n1\n0\n1\n0\n1\n1\n1\n1\n1\n1\n"),
                          ("-1", b"0\n0\n"), ("12", b"0\n0\n"), (str(2**80), b"0\n0\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeDynamicGenerators.external_width()",
                     "--", width, root=root, env=env)
        assert oracle == output, (width, oracle)
        if paths:
            assert run(paths["external-width"]["executable"], width, root=root, env=env) == oracle
    if paths:
        error = b"** (ArgumentError) native binary generator matched a zero-width frame\n"
        assert run(paths["external-width"]["executable"], "0", root=root, env=env, error=error) == b""


def check_reductions(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeReductions.main()", root=root, env=env)
    assert oracle == b"initialize\n1\n3\nlater clause\n9\ninitialize\n1\npayload\ninitialize\n4\n"
    error = b"** (CaseClauseError) no case clause matching:\n\n    0\n\n"
    failed = run("elixir", "-r", source, "-e", "NativeReductions.mismatch()", root=root, env=env, error=error)
    assert failed == b"before\n"
    if paths:
        assert run(paths["reductions"]["executable"], root=root, env=env) == oracle
        assert run(paths["reduce-mismatch"]["executable"], root=root, env=env, error=error) == failed

    for args, transitions in [
        ((), b"unset\n"), (("one",), b"first\none\n"), (("one", "two"), b"first\nsecond\none\ntwo\n"),
        (("one", "two", "three"), b"first\nsecond\nlater\none\nthree\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeReductions.layouts()", "--", *args,
                     root=root, env=env)
        assert oracle == b"words\nseed\n" + transitions, (args, oracle)
        if paths:
            assert run(paths["reduce-layouts"]["executable"], *args, root=root, env=env) == oracle
    if paths:
        rejected = subprocess.run(
            ["exn", "check", source, "--native", "--entry", "NativeReductions.unbounded_layout/0",
             "--diagnostics", "json"], cwd=root, env=env, capture_output=True, timeout=30,
        )
        assert rejected.returncode == 1, rejected.stderr
        diagnostic = json.loads(rejected.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-LIMIT" and "did not stabilize" in diagnostic["message"]


def check_unique(source, paths, root, env):
    expected = b"yielded\n" * 6 + b"true\n" * 4 + b"1\ntrue\ntrue\n"
    for args in [(), ("xyz",)]:
        oracle = run("elixir", "-r", source, "-e", "NativeCollectionOptions.unique()", "--", *args, root=root, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            assert run(paths["unique"]["executable"], *args, root=root, env=env) == oracle


def check_into(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeCollectionOptions.into()", root=root, env=env)
    expected = b"binary seed\nwords\n" + b"yielded\n" * 4 + b"prefix BAC\nmap seed\ntrue\ntrue\nbinary seed\ntrue\nlist seed\ntrue\n"
    assert oracle == expected, oracle
    if paths:
        assert run(paths["into"]["executable"], root=root, env=env) == oracle
    bits = run("elixir", "-r", source, "-e", "NativeCollectionOptions.bits()", root=root, env=env)
    assert bits == b"true\ntrue\ntrue\n6\ntrue\ntrue\n", bits
    if paths:
        assert run(paths["into-bits"]["executable"], root=root, env=env) == bits


def check_filter_bindings(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeFilterBindings.main()", root=root, env=env)
    assert oracle == b"true\ntrue\n1\n2\n3\ntrue\ntrue\n", oracle
    error = b"** (MatchError) no match of right hand side value:\n\n    :bad\n\n"
    failed = run("elixir", "-r", source, "-e", "NativeFilterBindings.mismatch()", root=root, env=env, error=error)
    assert failed == b"before\n"
    if paths:
        assert run(paths["filter-bindings"]["executable"], root=root, env=env) == oracle
        assert run(paths["filter-mismatch"]["executable"], root=root, env=env, error=error) == failed


def check_custom_collectable(source, paths, root, env):
    for args, expected, error in [
        ((), b"seed\ninto\nsource\nyield\na\nyield\nb\nyield\ndone\nb\n", None),
        (("body-error",), b"seed\ninto\nsource\nyield\na\nyield\nhalt\ninitial\ninitial\n",
         b"** (RuntimeError) body failed\n"),
        (("halt-error",), b"seed\ninto\nsource\nyield\na\nyield\nhalt\nhalt-error\nhalt-error\n",
         b"** (RuntimeError) halt failed\n"),
        (("done-error",), b"seed\ninto\nsource\nyield\ndone-error\ndone\n",
         b"** (RuntimeError) done failed\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.main()", "--", *args,
                     root=root, env=env, error=error)
        assert oracle == expected, (args, oracle)
        if paths:
            native = run(paths["custom-collectable"]["executable"], *args, root=root, env=env, error=error)
            assert native == oracle
    empty = run("elixir", "-r", source, "-e", "NativeCustomCollection.empty()", root=root, env=env)
    assert empty == b"seed\ninto\ndone\ninitial\n"
    enumeration = run("elixir", "-r", source, "-e", "NativeCustomCollection.enumerable()", root=root, env=env)
    assert enumeration == (b"wrapper\nreduce\nitems\nx\ny\n2\n"
                           b"seed\ninto\nwrapper\nreduce\nitems\nc\ndone\nc\n"
                           b"wrapper\nreduce\nitems\n0\nrange\n2\n2\n"
                           b"wrapper\nreduce seed\nreduce\nitems\ns\n")
    for args, expected, error in [
        ((), b"value\nafter reduce\n", None),
        (("empty",), b"empty complete\n", None),
        (("skip",), b"skip complete\n", None),
        (("error",), b"", b"** (RuntimeError) body failed\n"),
        (("reduce",), b"1\n2\nreduce complete\n3\n", None),
        (("flat",), b"inner a\ninner b\naabb\n", None),
    ]:
        post_effect = run("elixir", "-r", source, "-e", "NativeCustomCollection.post_effect()", "--", *args,
                          root=root, env=env, error=error)
        assert post_effect == expected, post_effect
        if paths:
            assert run(paths["enumerable-completion"]["executable"], *args, root=root, env=env,
                       error=error) == post_effect
    for mode, expected in [
        ("left", b"guarded clause\na\nb\n2\n"),
        ("right", b"choose source\nright branch\nc\n1\n"),
        ("again", b"choose source\nconditional branch\nc\n1\n"),
        ("other", b"choose source\nfallback branch\na\nb\n2\n"),
    ]:
        guarded = run("elixir", "-r", source, "-e", "NativeCustomCollection.guarded_enum()", "--", mode,
                      root=root, env=env)
        assert guarded == expected, (mode, guarded)
        if paths:
            assert run(paths["guarded-enumerable"]["executable"], mode, root=root, env=env) == guarded
    for mode, expected, error in [
        ("ok", b"into\nreduce\nacquire\nyield\nitem\ncleanup\ndone\nitem\n", None),
        ("empty", b"into\nreduce\nacquire\ncleanup\ndone\ninitial\n", None),
        ("before-error", b"into\nreduce\nhalt\ninitial\ninitial\n", b"** (RuntimeError) before failed\n"),
        ("source-error", b"into\nreduce\nacquire\ncleanup\nhalt\ninitial\ninitial\n",
         b"** (RuntimeError) source failed\n"),
        ("body-error", b"into\nreduce\nacquire\nyield\ncleanup\nhalt\ninitial\ninitial\n",
         b"** (RuntimeError) body failed\n"),
        ("cleanup-error", b"into\nreduce\nacquire\nyield\nitem\ncleanup\nhalt\ninitial\ninitial\n",
         b"** (RuntimeError) cleanup failed\n"),
        ("double-error", b"into\nreduce\nacquire\nyield\ncleanup\nhalt\ninitial\ninitial\n",
         b"** (RuntimeError) cleanup failed\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.enumerable_cleanup()", "--", mode,
                     root=root, env=env, error=error)
        assert oracle == expected, (mode, oracle)
        if paths:
            assert run(paths["enumerable-cleanup"]["executable"], mode, root=root, env=env, error=error) == oracle
    for mode, expected in [
        ("take", b"selected delegate\nremote delegate\nprivate delegate\nfirst\nsecond\n"),
        ("direct", b"direct delegate\nfirst\nsecond\n"),
    ]:
        delegated = run("elixir", "-r", source, "-e", "NativeCustomCollection.delegated_enum()",
                        "--", mode, root=root, env=env)
        assert delegated == expected, (mode, delegated)
        if paths:
            assert run(paths["delegated-enumerable"]["executable"], mode, root=root, env=env) == delegated
    error = b"** (FunctionClauseError) no function clause matching in Enumerable.NativeGuardedSource.reduce/3"
    unhandled = run("elixir", "-r", source, "-e", "NativeCustomCollection.guarded_enum()", "--", "missing",
                    root=root, env=env, error=error + b"    \n")
    assert unhandled == b""
    if paths:
        assert run(paths["guarded-enumerable"]["executable"], "missing", root=root, env=env,
                   error=error + b"\n") == unhandled
    if paths:
        assert run(paths["custom-empty"]["executable"], root=root, env=env) == empty
        assert run(paths["custom-enumerable"]["executable"], root=root, env=env) == enumeration
        rejected = subprocess.run(
            ["exn", "check", source, "--native", "--entry", "NativeCustomCollection.result_read/0",
             "--diagnostics", "json"], cwd=root, env=env, capture_output=True, timeout=30,
        )
        assert rejected.returncode == 1, rejected.stderr
        diagnostic = json.loads(rejected.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-PROTOCOL" and "requires Enum.reduce/3" in diagnostic["message"]

    for mode, expected, error in [
        ("all", b"first\nsecond\nnext\nthree\n", None),
        ("empty", b"empty\n", None),
        ("failure", b"first\nhalt initial\n", b"** (RuntimeError) collector body failed\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.changing_collector()", "--", mode,
                     root=root, env=env, error=error)
        assert oracle == expected, (mode, oracle)
        if paths:
            assert run(paths["changing-collector"]["executable"], mode, root=root, env=env, error=error) == oracle
    if paths:
        rejected = subprocess.run(
            ["exn", "check", source, "--native", "--entry", "NativeCustomCollection.growing_collector/0",
             "--diagnostics", "json"], cwd=root, env=env, capture_output=True, timeout=30,
        )
        assert rejected.returncode == 1, rejected.stderr
        diagnostic = json.loads(rejected.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-LIMIT" and "custom collector accumulator layouts" in diagnostic["message"]
        assert diagnostic["span"]["file"] == str(source)


def check_event_index(source, paths, root, env):
    for arguments, expected in [
        ((), b"3\ninteger\nfloat\ntext\n"),
        (("real:one",), b"1\nmissing\nfloat\nmissing\n"),
        (("int:1", "int:+1", "int:oops", "text:label", "ignored"), b"2\ninteger\nmissing\ntext\n"),
        (("text:", "int:", "ignored"), b"0\nmissing\nmissing\nmissing\n"),
        (("int:9223372036854775808", "int:09223372036854775808", "text:λ", "text:label", "real:one"),
         b"4\nmissing\nfloat\ntext\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "ExNativeEventIndex.main()", "--", *arguments,
                     root=root, env=env)
        assert oracle == expected, (arguments, oracle)
        if paths:
            assert run(paths["event-index"]["executable"], *arguments, root=root, env=env) == oracle


def check_enum_map(source, paths, root, env):
    prefix = b"source\nmapper\na\nb\nprefix:a\nprefix:b\nmapper\ntrue\ntrue\ntrue\nchoose source\nright branch\ntrue\n"
    for args in [(), ("one", "two")]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.mapping()", "--", *args,
                     root=root, env=env)
        assert oracle == prefix + f"{len(args)}\n".encode(), (args, oracle)
        if paths:
            assert run(paths["enum-map"]["executable"], *args, root=root, env=env) == oracle


def check_enum_reduce(source, paths, root, env):
    prefix = b"source\nseed\nreducer\ntrue\nseed\nreducer\ntrue\n3\ntrue\nseed\nreducer\nchoose source\nright branch\ntrue\n"
    for args, final in [((), b"empty\n"), (("one", "two"), b"two\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.reducing()", "--", *args,
                     root=root, env=env)
        assert oracle == prefix + final, (args, oracle)
        if paths:
            assert run(paths["enum-reduce"]["executable"], *args, root=root, env=env) == oracle


def check_enum_filter(source, paths, root, env):
    prefix = b"source\npredicate\na\nb\ntrue\npredicate\ntrue\ntrue\ntrue\npredicate\nchoose source\nright branch\na\nb\ntrue\n"
    for args, remaining in [((), b""), (("this", "skip", "also"), b"this|also")]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.filtering()", "--", *args,
                     root=root, env=env)
        assert oracle == prefix + remaining + b"\n", (args, oracle)
        if paths:
            assert run(paths["enum-filter"]["executable"], *args, root=root, env=env) == oracle


def check_enum_each(source, paths, root, env):
    prefix = b"source\nmapper\na\nb\nok\nmapper\nok\n3\n2\n1\nok\n"
    for args, printed in [((), b""), (("one", "two"), b"one\ntwo\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.each()", "--", *args,
                     root=root, env=env)
        assert oracle == prefix + printed + b"ok\n+---+---+---+\ntrue\nsource\nmapper\na\nb\nseparator\nprefix:a|prefix:b\n", (args, oracle)
        if paths:
            assert run(paths["enum-each"]["executable"], *args, root=root, env=env) == oracle


def check_find_index(source, paths, root, env):
    prefix = b"index source\nindex predicate\nskip\nhit\n1\nindex predicate\n\n"
    for args, index in [((), b""), (("hit", "later"), b"0"), (("skip", "hit", "later"), b"1")]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.finding_index()", "--", *args,
                     root=root, env=env)
        assert oracle == prefix + index + b"\n2\n", (args, oracle)
        if paths:
            assert run(paths["enum-find-index"]["executable"], *args, root=root, env=env) == oracle


def check_split_with(source, paths, root, env):
    prefix = b"index source\nindex predicate\nskip\nhit\nnever\ntrue\nindex predicate\ntrue\n"
    for args, partition in [((), b"\n\n"), (("before", "hit", "later", "hit"), b"hit|hit\nbefore|later\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.partitioning()", "--", *args,
                     root=root, env=env)
        assert oracle == prefix + partition, (args, oracle)
        if paths:
            assert run(paths["enum-split-with"]["executable"], *args, root=root, env=env) == oracle


def check_list_layouts(source, paths, root, env):
    for args, expected in [
        ((), b"true\n\n0\n0\n"),
        (("integers",), b"2\n0\n5\n12\n10\n15\ntrue\n2\n3\n0\n"),
        (("two", "five", "later"), b"two\nfive\nlater\ntrue\n1\n0\n3\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.list_layouts()", "--", *args,
                     root=root, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            assert run(paths["list-layouts"]["executable"], *args, root=root, env=env) == oracle


def check_enum_map_join(source, paths, root, env):
    prefix = b"source\nmapper\na\nb\nprefix:aprefix:b\nmapper\ntrue\n"
    suffix = b"\ntrue\nchoose source\nright branch\nyz\nfirst\nstop\ncaught mapper\n"
    for args, joined in [((), b""), (("one", "", "two"), b"onetwo")]:
        oracle = run("elixir", "-r", source, "-e", "NativeCustomCollection.joining()", "--", *args,
                     root=root, env=env)
        assert oracle == prefix + joined + suffix, (args, oracle)
        if paths:
            assert run(paths["enum-map-join"]["executable"], *args, root=root, env=env) == oracle


def check_string_join(source, paths, root, env):
    for args, expected in [
        ((), b"\n"),
        (("one", "two"), b"one|two\n"),
        (("mixed",), b"ok|2\n"),
        (("scalar", str(2**100)), f"ok||binary|{2**100}|1.5|café\n".encode()),
        (("effects",), b"map a\nmap b\nstringify\nstringify\nab\nseparator\n3-ready\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeStringJoin.main()", "--", *args,
                     root=root, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            assert run(paths["enum-string-join"]["executable"], *args, root=root, env=env) == oracle


def check_string_split(source, paths, root, env):
    for entry, args, expected in [
        ("main", ("binary",), b'4\n<<255>>\n<<3>>\n""\n""\n'),
        ("main", ("", ""), b'2\n""\n""\n'),
        ("main", ("", "x"), b'1\n""\n'),
        ("main", ("one", "", ""), b"0\n"),
        ("main", ("one", "a<b", "<"), b'1\n"a<b"\n'),
        ("main", ("trim", " a  b  c  ", " "), b'3\n"a"\n"b"\n" c  "\n'),
        ("main", ("first", "|a||b", "|"), b'2\n""\n"a||b"\n'),
        ("main", ("huge", "1|2||3"), b'4\n"1"\n"2"\n""\n"3"\n'),
        ("main", ("effects", "left:right:rest", ":"), b'source\npattern\n2\n"left"\n"right:rest"\n'),
        ("main", ("abababcabab", "abab"), b'3\n""\n"abc"\n""\n'),
        ("main", ("aaaaa", "aa"), b'3\n""\n""\n"a"\n'),
        ("main", ("é👩‍🔬\r\n", ""), '5\n""\n"é"\n"👩\\u200D🔬"\n"\\r\\n"\n""\n'.encode()),
        ("literal", ("left<tag<tail",), b'2\n"left"\n"tag<tail"\n'),
    ]:
        oracle = run("elixir", "-r", source, "-e", f"NativeStringSplit.{entry}()", "--", *args,
                     root=root, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            key = "string-split" if entry == "main" else "string-split-literal"
            assert run(paths[key]["executable"], *args, root=root, env=env) == oracle


def check_regex_split(source, paths, root, env):
    for args, expected in [
        (("default", "", ""), b'1\n""\n'),
        (("trim", "", ""), b"0\n"),
        (("default", "a", "a"), b'2\n""\n""\n'),
        (("default", " ", " a   b "), b'6\n""\n"a"\n""\n""\n"b"\n""\n'),
        (("trim", " ", " a   b    c   "), b'3\n"a"\n"b"\n"   c   "\n'),
        (("parts", r"\s+", 'tag   id="v" x="y"'), b'2\n"tag"\n"id=\\"v\\" x=\\"y\\""\n'),
        (("parts", "", "ab"), b'2\n""\n"ab"\n'),
        (("default", "(?:|a)", "ab"), b'4\n""\n""\n"b"\n""\n'),
        (("default", "a*", "baab"), b'4\n""\n"b"\n"b"\n""\n'),
        (("default", "(?=z)", "abczz"), b'3\n"abc"\n"z"\n"z"\n'),
        (("default", "(*CRLF)a*", "\r\nb\r\n"), b'5\n""\n"\\r\\n"\n"b"\n"\\r\\n"\n""\n'),
        (("unicode", "", "café🙂"), '7\n""\n"c"\n"a"\n"f"\n"é"\n"🙂"\n""\n'.encode()),
        (("unicode", "(?=é)|é", "xééy"), b'4\n"x"\n""\n""\n"y"\n'),
        (("default", "--", "unmatched"), b'1\n"unmatched"\n'),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeRegexSplit.main()", "--", *args,
                     root=root, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            assert run(paths["regex-split"]["executable"], *args, root=root, env=env) == oracle


def check_regex_scan(source, paths, root, env):
    elixir = ["elixir", "-r", source, "-e", "NativeRegexScan.main()", "--"]
    native = [paths["regex-scan"]["executable"]] if paths else None
    for args, expected in [
        (("plain", "ab|bc|cd", "abbccd"), b'3\nrow\n"ab"\nrow\n"bc"\nrow\n"cd"\n'),
        (("plain", "^|$", "abc"), b'2\nrow\n""\nrow\n""\n'),
        (("plain", "not", "abc"), b"0\n"),
        (("groups", "(a)?b", "b ab b"), b'3\nrow\nrow\n"a"\nrow\n'),
        (("groups", "b", "b b"), b"2\nrow\nrow\n"),
        (("all-names", "b", "b b"), b"0\n"),
        (("all-names", "(?<word>a)?b", "b ab b"), b'3\nrow\n""\nrow\n"a"\nrow\n""\n'),
        (("selected", "(?<word>a)?b", "b ab b"), b'3\nrow\n""\n""\nrow\n""\n"a"\nrow\n""\n""\n'),
        (("none", "b", "b b"), b"0\n"),
        (("indices", "=+", "=ü†ƒ8===", "0"), b"2\n0\n1\n9\n3\n"),
        (("indices", "=+", "=ü†ƒ8===", "1"), b"1\n9\n3\n"),
        (("indices", "=+", "=ü†ƒ8===", "100"), b"0\n"),
        (("indices", "", "café🙂", "0"), b"6\n0\n0\n1\n0\n2\n0\n3\n0\n5\n0\n9\n0\n"),
    ]:
        assert run(*elixir, *args, root=root, env=env) == expected, args
        if native:
            assert run(*native, *args, root=root, env=env) == expected, args
    for offset, error in [
        ("-1", b"** (ArgumentError) errors were found at the given arguments:\n\n  * 3rd argument: invalid options"),
        ("2", b"** (ArgumentError) argument error"),
    ]:
        for command in [elixir, native] if native else [elixir]:
            assert run(*command, "indices", "=+", "=ü†ƒ8===", offset, root=root, env=env,
                       error=error) == b""


def check_map_new(source, paths, root, env):
    for args, expected in [
        (("list", "first", "last"), b"callback\nfirst\nlast\n1\nlast\n"),
        (("list",), b"callback\n0\n\n"),
        (("empty",), b"callback\ntrue\n"),
        (("range",), b"4\n3\n"),
        (("exact",), b"integer\nfloat\n"),
        (("attributes", 'id="early" label="café" id="late"'), "2\nlate\ncafé\n".encode()),
        (("attributes", ""), b"0\n\n\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeMapBuild.main()", "--", *args,
                     root=root, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            assert run(paths["map-new"]["executable"], *args, root=root, env=env) == oracle


def check_binary_prefix(source, paths, root, env):
    for args, expected in [
        (("starts", "abc", "ab"), b"true\n"),
        (("starts", "abc", "abcd"), b"false\n"),
        (("starts", "", ""), b"true\n"),
        (("starts", "é", "e"), b"true\n"),
        (("list", "abc", "no", "ab"), b"true\n"),
        (("list", "abc"), b"false\n"),
        (("list", "", ""), b"true\n"),
        (("dynamic", "abc", "none"), b"false\n"),
        (("dynamic", "abc", "ab"), b"true\n"),
        (("replace", "abcabc", "abc", "z"), b'"zabc"\n'),
        (("replace", "abc", "abc", ""), b'""\n'),
        (("replace", "abc", "", "prefix-"), b'"prefix-abc"\n'),
        (("replace", "abc", "x", "unseen"), b'"abc"\n'),
        (("replace", "é!", "e", "a"), '"á!"\n'.encode()),
        (("binary",), b"true\n<<128>>\n"),
        (("effects",), b"subject\nprefix\nreplacement\nabc\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativePrefix.main()", "--", *args,
                     root=root, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            assert run(paths["binary-prefix"]["executable"], *args, root=root, env=env) == oracle
    literal = run("elixir", "-r", source, "-e", "NativePrefix.literal()", root=root, env=env)
    assert literal == b"true\nfalse\n"
    if paths:
        assert run(paths["binary-prefix-literal"]["executable"], root=root, env=env) == literal


def check_graphs(paths):
    if paths:
        for name, app in paths.items():
            report = json.loads((Path(app["evidence"]) / "reachability.json").read_text())
            bigint = {
                "wide-ranges", "reductions", "map-generators", "event-index", "external-width", "list-layouts",
                "enumerable-completion", "mixed-enumerable", "enumerable-branches",
                "enumerable-mixed-cleanup", "filter-bindings", "collector-choice",
            }
            expected = ["ibig"] if name in bigint else []
            if name == "enum-string-join":
                expected = ["ibig", "otp-ryu"]
            elif name == "string-split":
                expected = ["unicode-segmentation"]
            elif name == "regex-split":
                expected = ["pcre2"]
            elif name in {"regex-scan", "map-new"}:
                expected = ["ibig", "pcre2"]
            assert report["dependencies"] == expected, (name, report["dependencies"])
            if name in {"reductions", "reduce-mismatch", "reduce-layouts"}:
                assert "for-reduce" in report["capabilities"]
                assert ("for-reduce-layouts" in report["capabilities"]) == (name == "reduce-layouts")
            elif name == "unique":
                assert {"for-list", "for-uniq"} <= report["capabilities"].keys()
            elif name == "into":
                assert {"for-list", "for-uniq", "for-into", "for-binary-collection"} <= report["capabilities"].keys()
            elif name in {"custom-collectable", "custom-empty", "custom-enumerable"}:
                assert {"for-into", "custom-collectable"} <= report["capabilities"].keys()
                assert "Collectable.NativeCollectBuffer.into/1" in report["functions"]
                if name == "custom-enumerable":
                    assert {"custom-enumerable", "for-range"} <= report["capabilities"].keys()
            elif name == "guarded-enumerable":
                assert {"custom-enumerable", "for-list"} <= report["capabilities"].keys()
            elif name == "enumerable-completion":
                assert {"custom-enumerable", "enumerable-completion", "for-list"} <= report["capabilities"].keys()
            elif name == "enumerable-result":
                expected = {"custom-enumerable", "enumerable-completion", "enum-reduce-layouts", "list-or-range-enumerable"}
                assert expected <= report["capabilities"].keys()
            elif name == "for-enumerable-result":
                expected = {"custom-enumerable", "enumerable-completion", "for-reduce", "for-reduce-layouts", "list-or-range-enumerable"}
                assert expected <= report["capabilities"].keys()
            elif name == "enumerable-branches":
                expected = {"custom-enumerable", "enumerable-cleanup", "enumerable-completion", "list-or-range-enumerable"}
                assert expected <= report["capabilities"].keys()
            elif name == "enumerable-mixed-cleanup":
                expected = {"custom-enumerable", "enumerable-cleanup", "enumerable-completion", "list-or-range-enumerable"}
                assert expected <= report["capabilities"].keys()
            elif name == "collector-choice":
                assert {"for-into", "custom-collectable"} <= report["capabilities"].keys()
            elif name == "mixed-enumerable":
                assert {"custom-enumerable", "enumerable-cleanup", "list-or-range-enumerable"} <= report["capabilities"].keys()
            elif name == "enumerable-cleanup":
                assert {"enumerable-cleanup", "custom-enumerable", "custom-collectable"} <= report["capabilities"].keys()
            elif name == "delegated-enumerable":
                assert {"custom-enumerable", "for-list"} <= report["capabilities"].keys()
                reached_sources = {entry for path in report["functions"].values() for entry in path}
                assert {
                    "Enumerable.NativeDelegatedSource.reduce/3",
                    "NativeDelegation.traversal/3",
                    "NativeDelegation.finish/3",
                } <= reached_sources, report["functions"]
            elif name == "changing-collector":
                assert {"custom-collectable", "custom-collector-layouts", "for-into"} <= report["capabilities"].keys()
            elif name == "event-index":
                assert {"for-into", "try-rescue", "typed-map", "with"} <= report["capabilities"].keys()
            elif name == "enum-map":
                assert {"enum-map", "custom-enumerable", "for-map", "for-range"} <= report["capabilities"].keys()
                assert "enum-map-join" not in report["capabilities"]
            elif name == "enum-each":
                assert {"enum-each", "binary-assembly", "for-range"} <= report["capabilities"].keys()
                assert "enum-map-join" not in report["capabilities"]
            elif name == "enum-filter":
                assert {"enum-filter", "custom-enumerable", "for-map", "for-range"} <= report["capabilities"].keys()
            elif name == "enum-find-index":
                assert "enum-find-index" in report["capabilities"]
            elif name == "enum-split-with":
                assert "enum-split-with" in report["capabilities"]
            elif name == "list-layouts":
                assert {"for-list", "enum-each", "enum-map", "enum-find-index", "enum-split-with"} <= report["capabilities"].keys()
            elif name == "enum-map-join":
                assert {"enum-map", "enum-map-join", "binary-assembly"} <= report["capabilities"].keys()
                rust = (Path(app["evidence"]) / "main.rs").read_text()
                assert "List::from_values(_collected.into_iter())" not in rust
            elif name == "enum-string-join":
                assert "String.Chars.NativeJoinedWord.to_string/1" in report["functions"]
                assert "enum-map-join" not in report["capabilities"]
            elif name in {"string-split", "string-split-literal"}:
                assert {"split-pattern", "split-binary-pattern"} <= report["capabilities"].keys()
                assert ("split-grapheme-pattern" in report["capabilities"]) == (name == "string-split")
            elif name == "regex-split":
                assert {"regex", "regex-split", "split-pattern"} <= report["capabilities"].keys()
                assert "split-binary-pattern" not in report["capabilities"]
            elif name in {"regex-scan", "map-new"}:
                assert {"regex", "regex-scan", "regex-captures"} <= report["capabilities"].keys()
                assert ("map-new" in report["capabilities"]) == (name == "map-new")
            elif name in {"binary-prefix", "binary-prefix-literal"}:
                assert "binary-starts-with" in report["capabilities"]
                assert ("binary-replace-prefix" in report["capabilities"]) == (name == "binary-prefix")
            elif name == "enum-reduce":
                assert {"enum-reduce", "enum-reduce-layouts", "custom-enumerable", "bit-segments"} <= report["capabilities"].keys()
            elif name == "into-bits":
                assert {"for-uniq", "for-into", "bit-writer"} <= report["capabilities"].keys()
            elif name in {"filter-bindings", "filter-mismatch"}:
                assert {"for-list", "pattern-assignment"} <= report["capabilities"].keys()
            elif name in {"dynamic-generators", "external-width"}:
                assert {"for-list", "for-binary", "for-variable-binary"} <= report["capabilities"].keys()
            elif name == "map-generators":
                assert {"for-map", "for-reduce", "for-into"} <= report["capabilities"].keys()
            else:
                generator = "for-binary" if name == "binary-generators" else "for-range"
                assert {"for-list", generator} <= report["capabilities"].keys()


def check_mixed_enumerable(source, paths, root, env):
    for mode, start, document, count in [
        ("range", b"range source\n", b"[9, 7, 5]\n", 3),
        ("list", b"list source\n", '["café", "last"]\n'.encode(), 2),
        ("empty", b"empty list\n", b"[]\n", 0),
    ]:
        for word in ("café", "fail"):
            rendered = document.replace("café".encode(), word.encode()) if mode == "list" else document
            one = start + b"item\n" * count + b"cleanup\n" + rendered
            failed = word == "fail" and count > 0
            final = start + (b"" if failed else b"item\n" * count) + b"cleanup\n"
            final += b":failed\n" if failed else f"{count}\n".encode()
            expected = one * 2 + final
            args = (mode, word)
            oracle = run("elixir", "-r", source, "-e", "NativeMixedEnumerable.main()", "--", *args, root=root, env=env)
            assert oracle == expected, (args, oracle)
            if paths:
                native = run(paths["mixed-enumerable"]["executable"], *args, root=root, env=env)
                assert native == expected, (args, native)
    if paths:
        invalid = subprocess.run(
            ["exn", "check", source.with_name("invalid-delegate.ex"), "--native",
             "--entry", "NativeInvalidDelegate.main/0", "--diagnostics", "json"],
            cwd=root, env=env, capture_output=True, timeout=30,
        )
        assert invalid.returncode == 1, invalid
        diagnostic = json.loads(invalid.stderr.splitlines()[-1])
        assert "delegated Enumerable reducer received an incompatible source type" in diagnostic["message"], diagnostic


def check_enumerable_result(source, paths, root, env):
    prefix = "source\ninitial\n"
    cases = {
        "plain": "1\n2\n{:pair, 1, 2}\n",
        "list": "1\n2\ncafé\n{:done, {:pair, 1, 2}}\n{:pair, 1, 2}\n",
        "range": "2\n1\ncafé\n{:done, {:pair, 2, 1}}\n{:pair, 2, 1}\n",
        "empty": "café\n{:done, :seed}\n:seed\n",
        "fail": "reducer rejected an item\n",
    }
    for mode, output in cases.items():
        args = (mode, "café")
        expected = (prefix + output).encode()
        oracle = run("elixir", "-r", source, "-e", "NativeEnumerableResult.main()", "--", *args, root=root, env=env)
        assert oracle == expected, (mode, oracle)
        if paths:
            native = run(paths["enumerable-result"]["executable"], *args, root=root, env=env)
            assert native == oracle, (mode, native)

    for mode, output in {
        "plain": "{:picked, 1}\n",
        "list": "café\n{:done, {:picked, 1}}\n{:picked, 1}\n",
        "range": "café\n{:done, {:picked, 1}}\n{:picked, 1}\n",
        "empty": "café\n{:done, :seed}\n:seed\n",
    }.items():
        args = (mode, "café")
        expected = (prefix + output).encode()
        oracle = run("elixir", "-r", source, "-e", "NativeEnumerableResult.comprehension()", "--", *args, root=root, env=env)
        assert oracle == expected, (mode, oracle)
        if paths:
            native = run(paths["for-enumerable-result"]["executable"], *args, root=root, env=env)
            assert native == oracle, (mode, native)

    if paths:
        rejected = subprocess.run(
            ["exn", "check", source, "--native", "--entry", "NativeEnumerableResult.unsupported/0", "--diagnostics", "json"],
            cwd=root, env=env, capture_output=True, timeout=30,
        )
        assert rejected.returncode == 1, rejected
        diagnostic = json.loads(rejected.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-PROTOCOL" and "requires Enum.reduce/3" in diagnostic["message"], diagnostic


def check_enumerable_branches(source, paths, root, env):
    for policy in ("always", "success"):
        for mode, count in [("range", 3), ("list", 2), ("empty", 0)]:
            for word in ("café", "fail"):
                prefix = f"{mode} input\n".encode()
                document = {
                    "range": b"[7, 5, 3]\n",
                    "list": f'["{word}", "end"]\n'.encode(),
                    "empty": b"[]\n",
                }[mode]
                finish = {
                    ("range", "always"): f"range cleanup {word}\n".encode(),
                    ("empty", "always"): b"empty cleanup\n",
                    ("range", "success"): f"range completion {word}\n".encode(),
                }.get((mode, policy), b"")
                mapped = prefix + b"item\n" * count + finish + document
                fails = word == "fail" and count > 0
                reduced = prefix + (b"" if fails else b"item\n" * count)
                reduced += b"" if fails and policy == "success" else finish
                reduced += b":failed\n" if fails else f"{count}\n".encode()
                expected = mapped * 2 + reduced

                args = (policy, mode, word)
                oracle = run("elixir", "-r", source, "-e", "NativeEnumerableBranches.main()", "--", *args,
                             root=root, env=env)
                assert oracle == expected, (args, oracle)
                if paths:
                    native = run(paths["enumerable-branches"]["executable"], *args, root=root, env=env)
                    assert native == expected, (args, native)


def check_mixed_cleanup(source, paths, root, env):
    cases = [
        ("always", "item", b"range input\n3\n2\n1\nalways completion\n", b"[3, 2, 1]\n", b"3\n"),
        ("always", "input failure", b"range input\nalways completion\n", b"failed\n", b"failed\n"),
        ("always", "callback failure", b"range input\n3\nalways completion\n", b"failed\n", b"failed\n"),
        ("success", "item", b"list input\nitem\nlast\nsuccess completion\n", b'["item", "last"]\n', b"2\n"),
        ("success", "input failure", b"list input\n", b"failed\n", b"failed\n"),
        ("success", "callback failure", b"list input\ncallback failure\n", b"failed\n", b"failed\n"),
        ("empty", "item", b"empty input\n", b"[]\n", b"0\n"),
    ]
    for mode, item, prefix, collected, count in cases:
        args = (mode, item)
        expected = (prefix + collected) * 2 + prefix + count
        oracle = run("elixir", "-r", source, "-e", "NativeMixedCleanupEntry.main()", "--", *args, root=root, env=env)
        assert oracle == expected, (args, oracle)
        if paths:
            result = run(paths["enumerable-mixed-cleanup"]["executable"], *args, root=root, env=env)
            assert result == oracle, (args, result)


def check_collector_choice(source, paths, root, env):
    for mode, tag, initial, final in [
        ("add", "added", 10, 16),
        ("subtract", "subtracted", 20, 14),
    ]:
        for option, result in [
            ("standard", f"1\n2\n3\n{{:{tag}, {final}}}\n"),
            ("empty", f"{{:{tag}, {initial}}}\n"),
            ("fail", f"1\n2\n{mode} halt {initial}\nfailed\n"),
        ]:
            args = (mode, option)
            expected = f"{mode} setup\n{result}".encode()
            oracle = run("elixir", "-r", source, "-e", "NativeCollectorChoiceEntry.main()", "--", *args,
                         root=root, env=env)
            assert oracle == expected, (args, oracle)
            if paths:
                native = run(paths["collector-choice"]["executable"], *args, root=root, env=env)
                assert native == oracle, (args, native)


if __name__ == "__main__":
    fixtures = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    event_index = Path(sys.argv[3]).resolve() if len(sys.argv) > 3 else fixtures.parents[1] / "examples/event-index.ex"
    with tempfile.TemporaryDirectory(prefix="exnative-comprehensions-") as scratch:
        root = Path(scratch)
        env = {"PATH": os.environ["PATH"], "HOME": str(root), "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2"}
        check_event_index(event_index, paths, root, env)
        check_enum_map(fixtures / "collectable.ex", paths, root, env)
        check_enum_map_join(fixtures / "collectable.ex", paths, root, env)
        check_string_join(fixtures / "string-join.ex", paths, root, env)
        check_string_split(fixtures / "string-split.ex", paths, root, env)
        check_regex_split(fixtures / "regex-split.ex", paths, root, env)
        check_regex_scan(fixtures / "regex-scan.ex", paths, root, env)
        check_map_new(fixtures / "regex-scan.ex", paths, root, env)
        check_binary_prefix(fixtures / "binary-prefix.ex", paths, root, env)
        check_enum_each(fixtures / "collectable.ex", paths, root, env)
        check_enum_filter(fixtures / "collectable.ex", paths, root, env)
        check_find_index(fixtures / "collectable.ex", paths, root, env)
        check_split_with(fixtures / "collectable.ex", paths, root, env)
        check_list_layouts(fixtures / "collectable.ex", paths, root, env)
        check_enum_reduce(fixtures / "collectable.ex", paths, root, env)
        check(fixtures / "comprehensions.ex", paths, root, env)
        check_map_generators(fixtures / "comprehensions.ex", paths, root, env)
        check_binary_generators(fixtures / "binary-generators.ex", paths, root, env)
        check_dynamic_generators(fixtures / "dynamic-generators.ex", paths, root, env)
        check_reductions(fixtures / "reductions.ex", paths, root, env)
        check_unique(fixtures / "options.ex", paths, root, env)
        check_into(fixtures / "options.ex", paths, root, env)
        check_custom_collectable(fixtures / "collectable.ex", paths, root, env)
        check_mixed_enumerable(fixtures / "mixed-enumerable.ex", paths, root, env)
        check_enumerable_result(fixtures / "enumerable-result.ex", paths, root, env)
        check_enumerable_branches(fixtures / "enumerable-branches.ex", paths, root, env)
        check_mixed_cleanup(fixtures / "enumerable-mixed-cleanup.ex", paths, root, env)
        check_collector_choice(fixtures / "collector-choice.ex", paths, root, env)
        check_filter_bindings(fixtures / "filters.ex", paths, root, env)
    check_graphs(paths)
    print("Comprehension generators, reductions, and exact uniqueness passed")
