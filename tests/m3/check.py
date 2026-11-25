import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def run(*args, root, env, status=0):
    result = subprocess.run(args, cwd=root, env=env, capture_output=True, timeout=30)
    assert result.returncode == status, (args, result.stderr.decode(errors="replace"))
    return result


def check(source, paths, root, env):
    suffix = b"zero\npositive\nguard fallthrough\nvalue\nrepeated variable\ntuple fallthrough\nnegative zero\npositive zero\n"
    controls = [
        ((), b"empty"),
        (("literal",), b"matched binary literal"),
        (("pin",), b"matched pin"),
        (("guard",), b"guarded"),
        (("fallback",), b"fallback"),
    ]
    for args, selected in controls:
        oracle = run("elixir", "-r", source, "-e", "NativeCase.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == b"subject\n" + selected + b"\n" + suffix, (args, oracle.stdout)
        if paths:
            assert run(paths["case"]["executable"], *args, root=root, env=env).stdout == oracle.stdout

    oracle = run("elixir", "-r", source, "-e", "NativeCase.missing()", root=root, env=env, status=1)
    assert oracle.stdout == b"before\n" and b"(CaseClauseError)" in oracle.stderr and b":miss" in oracle.stderr
    segment = run("elixir", "-r", source, "-e", "NativeCase.segment()", root=root, env=env).stdout
    assert segment == b"65\n"
    compound = run(
        "elixir", "-r", source, "-e", "NativeCase.compound_failure()", root=root, env=env, status=1,
    )
    message = b'** (CaseClauseError) no case clause matching:\n\n    {:received, ["text", <<0, 255>>, 4096], ~c"ab"}\n\n'
    assert compound.stdout == b"before\n" and message in compound.stderr, compound.stderr
    if not paths:
        return

    native_compound = run(paths["compound-failure"]["executable"], root=root, env=env, status=1)
    assert native_compound.stdout == compound.stdout and native_compound.stderr == message
    native = run(paths["missing"]["executable"], root=root, env=env, status=1)
    assert native.stdout == oracle.stdout
    assert b"(CaseClauseError)" in native.stderr and b":miss" in native.stderr
    assert run(paths["segment"]["executable"], root=root, env=env).stdout == segment

    for name in ("case", "missing", "segment"):
        app = paths[name]
        report = json.loads((Path(app["evidence"]) / "reachability.json").read_text())
        assert report["dependencies"] == []
        assert "ordered-case" in report["capabilities"]

    result = run(
        "exn", "check", source, "--native", "--entry", "NativeCase.composite_key/0",
        "--diagnostics", "json", root=root, env=env, status=1,
    )
    diagnostic = json.loads(result.stderr.splitlines()[-1])
    assert diagnostic["code"] == "EXN-TYPE", diagnostic
    assert "map pattern keys" in diagnostic["message"], diagnostic
    assert diagnostic["span"]["file"] == str(source), diagnostic


def check_function_clauses(source, paths, root, env):
    suffix = b"true\nfalse\nguard accepted\nguard accepted\nguard fallthrough\n66\nshort\n7\nwrong_prefix\n"
    for args, selection in [
        ((), b"default"),
        (("literal",), b"first clause"),
        (("match",), b"repeated argument"),
        (("fallback",), b"fallback"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeFunctionClauses.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == selection + b"\n" + suffix, (args, oracle.stdout)
        if paths:
            assert run(paths["functions"]["executable"], *args, root=root, env=env).stdout == oracle.stdout

    oracle = run("elixir", "-r", source, "-e", "NativeFunctionClauses.missing()", root=root, env=env, status=1)
    assert oracle.stdout == b"before\n" and b"(FunctionClauseError)" in oracle.stderr and b"only/1" in oracle.stderr
    if paths:
        native = run(paths["function-missing"]["executable"], root=root, env=env, status=1)
        assert native.stdout == oracle.stdout
        assert b"(FunctionClauseError)" in native.stderr and b"NativeFunctionClauses.only/1" in native.stderr
        for name in ("functions", "function-missing"):
            evidence = Path(paths[name]["evidence"])
            report = json.loads((evidence / "reachability.json").read_text())
            assert "function-clauses" in report["capabilities"]
            assert report["dependencies"] == []


def check_map_errors(source, paths, root, env):
    for args, value in [
        ((), b'%{a: %NativeDetail{z: 1, a: 2}, "bad key": 10}'),
        (("keys",), b'%{-20 => :neg, 10 => :ten, -12.5 => :other, 1.0 => :one, "key" => :end}'),
        (("tuples",), b'%{{:b} => :s, {:a, 1} => :i, {:a, 1.0} => :f, "z" => :b}'),
        (("empty",), b"%{}"),
    ]:
        message = b"** (CaseClauseError) no case clause matching:\n\n    " + value + b"\n\n"
        oracle = run("elixir", "-r", source, "-e", "NativeCase.map_failure()", "--", *args,
                     root=root, env=env, status=1)
        assert oracle.stdout == b"before\n" and message in oracle.stderr, (args, oracle.stderr)
        if paths:
            native = run(paths["map-failure"]["executable"], *args, root=root, env=env, status=1)
            assert native.stdout == b"before\n" and native.stderr == message


def check_list_patterns(source, paths, root, env):
    for args, first_lines in [
        ((), b"empty\n"),
        (("literal",), b"literal\n"),
        (("word", "word"), b"repeated\n"),
        (("a", "b", "c"), b"a\nb|c\n"),
        (("single",), b"single\n\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeListPatterns.main()", "--", *args, root=root, env=env)
        suffix = b"8\n9\n42\na\nb\ntail\ntrue\nempty tail\ntrue\ntail\ntrue\ntrue\nprefix\ntail\ntrue\ntrue\n"
        assert oracle.stdout == first_lines + suffix, (args, oracle.stdout)
        if paths:
            assert run(paths["lists"]["executable"], *args, root=root, env=env).stdout == oracle.stdout

    for args, expected in [
        ((), b"guard fallthrough\nnot a nonempty list\n"),
        (("match", "tail"), b"matched head\nmatch\n1\n"),
        (("mixed",), b"guard fallthrough\ntyped list\n1\n"),
        (("nonlist",), b"guard fallthrough\nnot a nonempty list\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeListPatterns.access()", "--", *args, root=root, env=env)
        assert oracle.stdout == expected + b"A\nwrong width\n", (args, oracle.stdout, oracle.stderr)
        if paths:
            native = run(paths["list-access"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (args, native.stderr)

    message = b"** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a nonempty list\n\n"
    for args in [(), ("head",)]:
        oracle = run("elixir", "-r", source, "-e", "NativeListPatterns.access_error()", "--", *args,
                     root=root, env=env, status=1)
        assert oracle.stdout == b"" and message in oracle.stderr, (args, oracle.stderr)
        if paths:
            native = run(paths["list-access-error"]["executable"], *args, root=root, env=env, status=1)
            assert native.stdout == b"" and native.stderr == message, (args, native.stderr)
    if paths:
        report = json.loads((Path(paths["lists"]["evidence"]) / "reachability.json").read_text())
        assert report["dependencies"] == []


def check_map_patterns(source, paths, root, env):
    prefix = b"present nil\npresent\nabsent\n"
    suffix = b"record\nsame_tag\nwrong_module\nmap\nfloat\nnested\n"
    for args, lookup, matched in [
        ((), b"42\n", b"named\n2\nnamed\n"),
        (("record",), b"missing\n", b"record\nrecord\n"),
        (("tag",), b"missing\n", b"tagged\ntagged\n"),
        (("dynamic",), b"missing\n", b"other map\npinned\n"),
        (("empty",), b"missing\n", b"other map\nkey absent\n"),
        (("other",), b"missing\n", b"other term\nkey absent\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeMapPatterns.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == prefix + lookup + suffix + matched, (args, oracle.stdout)
        if paths:
            assert run(paths["maps"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    if paths:
        report = json.loads((Path(paths["maps"]["evidence"]) / "reachability.json").read_text())
        assert report["dependencies"] == []


def check_with(source, paths, root, env):
    for argument, expected in [
        ("uri", b"pinned\n"),
        ("record", b"Elixir.NativeWithRecord\n"),
        ("map", b"custom\n"),
        ("tag", b"tag_only\n"),
        ("nonatom", b"ordinary_map\n"),
        ("plain", b"ordinary_map\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeWith.struct_patterns()", "--", argument,
                     root=root, env=env)
        assert oracle.stdout == expected, (argument, oracle.stdout)
        if paths:
            native = run(paths["with-struct-patterns"]["executable"], argument, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (argument, native)

    for argument, checks, term in [
        ("atom", b"true\nfalse", b":denied"),
        ("payload", b"false\ntrue", b'{:denied, "payload"}'),
    ]:
        expected = checks + b"\nno with clause matching:\n\n    " + term + b"\n\n"
        oracle = run("elixir", "-r", source, "-e", "NativeWith.rescued_term()", "--", argument,
                     root=root, env=env)
        assert oracle.stdout == expected, (argument, oracle.stdout)
        if paths:
            native = run(paths["with-rescued-term"]["executable"], argument, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (argument, native)

    expected = b"** (WithClauseError) no with clause matching:\n\n    46\n\n"
    oracle = run("elixir", "-r", source, "-e", "NativeWith.rescued_term()", "--", "unhandled",
                 root=root, env=env, status=1)
    assert oracle.stdout == b"" and oracle.stderr.startswith(expected), oracle
    if paths:
        native = run(paths["with-rescued-term"]["executable"], "unhandled",
                     root=root, env=env, status=1)
        assert native.stdout == b"" and native.stderr == expected, native

    cases = [
        ((), b"after read\nafter assignment\n7\nfalse\n"),
        (("low",), b"after read\nafter assignment\nguard failed\nfalse\n"),
        (("other",), b"denied\ntrue\n"),
    ]
    for args, expected in cases:
        oracle = run("elixir", "-r", source, "-e", "NativeWith.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == expected, (args, oracle.stdout)
        if paths:
            assert run(paths["with"]["executable"], *args, root=root, env=env).stdout == oracle.stdout

    for args, expected in [((), b"inner\ninner\nnote\nnote\nstep\nouter\ninner\nnote\nstep\ncopied\ncopied\nnote\nouter\n"),
                           (("denied",), b"inner\ninner\nouter\nouter\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeWith.nested()", "--", *args, root=root, env=env)
        assert oracle.stdout == expected, (args, oracle.stdout)
        if paths:
            assert run(paths["with-nested"]["executable"], *args, root=root, env=env).stdout == oracle.stdout

    for entry, name, message in [
        ("unmatched_else", "with-else-error", b"** (WithClauseError) no with clause matching:\n\n    :bad\n\n"),
        ("bad_assignment", "with-match-error", b"** (MatchError) no match of right hand side value:\n\n    :bad\n\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", f"NativeWith.{entry}()", root=root, env=env, status=1)
        assert oracle.stdout == b"before\n" and message in oracle.stderr, oracle.stderr
        if paths:
            native = run(paths[name]["executable"], root=root, env=env, status=1)
            assert native.stdout == oracle.stdout
            assert native.stderr == message, native.stderr
    if paths:
        for name in ("with", "with-nested", "with-else-error", "with-match-error"):
            report = json.loads((Path(paths[name]["evidence"]) / "reachability.json").read_text())
            assert "with" in report["capabilities"]
            assert report["dependencies"] == []


def check_type_guards(source, paths, root, env):
    suffix = b"boolean\natom\nevaluated\ntrue\ntrue\nfalse\ntrue\ntrue\ntrue\ntrue\n"
    for args, output, narrowed in [
        ((), b"29\n", b"5\n2\n3\n5\n1B\n2\nrejected\ninvalid_size\n5\n"),
        (("bytes",), b"5\n", b"16\n65\n1\n16\nother\naccepted\nvalid_size\nunavailable\n"),
        (("unaligned",), b"9\n", b"16\n65\nother\n16\nother\naccepted\nvalid_size\nunavailable\n"),
        (("empty",), b"5\n", b"0\nother\nother\n0\nother\nrejected\ninvalid_size\n0\n"),
        (("other",), b"5\n", b"other\nother\nother\nother\nother\naccepted\nvalid_size\nunavailable\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeTypeGuards.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == output + suffix + narrowed, (args, oracle.stdout)
        if paths:
            assert run(paths["guards"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    if paths:
        report = json.loads((Path(paths["guards"]["evidence"]) / "reachability.json").read_text())
        assert "type-predicates" in report["capabilities"]
        assert report["dependencies"] == []

    banner = b"** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a binary\n"
    for args, stdout, error in [((), b"", banner), (("pair",), b"", banner),
                                (("AB",), b"A\n", b""), (("pair", "AB"), b"A\n", b"")]:
        status = int(bool(error))
        oracle = run("elixir", "-r", source, "-e", "NativeTypeGuards.binary_part_arguments()", "--", *args,
                     root=root, env=env, status=status)
        assert oracle.stdout == b"source\nstart\nlength\n" + stdout, (args, oracle.stdout)
        assert oracle.stderr.startswith(error), (args, oracle.stderr)
        if paths:
            native = run(paths["binary-guard-arguments"]["executable"], *args, root=root, env=env, status=status)
            assert native.stdout == oracle.stdout and native.stderr == error, (args, native.stdout, native.stderr)

    banner = b"** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a bitstring\n"
    for args, output in [((), None), (("bytes",), None), (("bits", "bits"), b"3\n"),
                         (("bytes", "bits"), b"1\n"), (("bytes", "binary"), b"2\n")]:
        status = int(output is None)
        error = banner if status else b""
        oracle = run("elixir", "-r", source, "-e", "NativeTypeGuards.size_arguments()", "--", *args,
                     root=root, env=env, status=status)
        assert oracle.stdout == b"source\n" + (output or b"") and oracle.stderr.startswith(error), (args, oracle)
        if paths:
            native = run(paths["bit-size-arguments"]["executable"], *args, root=root, env=env, status=status)
            assert native.stdout == oracle.stdout and native.stderr == error, (args, native)


def check_cleanup(source, paths, root, env):
    for args, failure in [
        ((), None), (("body-error",), b":body_failed"),
        (("cleanup-error",), b":cleanup_failed"), (("both",), b":cleanup_failed"),
    ]:
        status = int(failure is not None)
        expected = b"body\ncleanup\n" if failure else b"body\ncleanup\nreturned\n"
        oracle = run("elixir", "-r", source, "-e", "NativeCleanup.main()", "--", *args,
                     root=root, env=env, status=status)
        assert oracle.stdout == expected, (args, oracle.stdout)
        message = b"** (MatchError) no match of right hand side value:\n\n    " + failure + b"\n\n" if failure else b""
        assert oracle.stderr.startswith(message), oracle.stderr
        if paths:
            native = run(paths["cleanup"]["executable"], *args, root=root, env=env, status=status)
            assert native.stdout == expected and native.stderr == message

    for args, stdout, message in [
        ((), b"body\nelse\nouter\ncleanup\nbody\n", b""),
        (("body-error",), b"body\ncleanup\n",
         b"** (MatchError) no match of right hand side value:\n\n    :body_failed\n\n"),
        (("else-error",), b"body\ncleanup\n",
         b'** (TryClauseError) no try clause matching:\n\n    {:wrong, "body"}\n\n'),
    ]:
        status = int(bool(message))
        oracle = run("elixir", "-r", source, "-e", "NativeCleanup.else_result()", "--", *args,
                     root=root, env=env, status=status)
        assert oracle.stdout == stdout and oracle.stderr.startswith(message), (args, oracle.stderr)
        if paths:
            native = run(paths["cleanup-else"]["executable"], *args, root=root, env=env, status=status)
            assert native.stdout == stdout and native.stderr == message

    for args, stdout, message in [
        ((), b"try\nelse\ncleanup\nsuccess\n", b""),
        (("case",), b"try\ncase rescue\ncleanup\ncase handled\n", b""),
        (("match",), b"try\nmatch rescue\ncleanup\nmatch handled\n", b""),
        (("cond",), b"try\nother rescue\ncleanup\nother handled\n", b""),
        (("else-error",), b"try\ncleanup\n",
         b"** (TryClauseError) no try clause matching:\n\n    :unexpected\n\n"),
    ]:
        status = int(bool(message))
        oracle = run("elixir", "-r", source, "-e", "NativeCleanup.rescued()", "--", *args,
                     root=root, env=env, status=status)
        assert oracle.stdout == stdout and message in oracle.stderr, (args, oracle.stderr)
        if paths:
            native = run(paths["cleanup-rescue"]["executable"], *args, root=root, env=env, status=status)
            assert native.stdout == stdout and native.stderr == message

    for args, stdout, message in [
        (("caught",), b"cleanup\n9\n", b""),
        ((), b"", "** (RuntimeError) café\n".encode()),
        (("dynamic",), b"evaluated\n", b"** (RuntimeError) evaluated\n"),
    ]:
        status = int(bool(message))
        oracle = run("elixir", "-r", source, "-e", "NativeCleanup.explicit_raise()", "--", *args,
                     root=root, env=env, status=status)
        assert oracle.stdout == stdout and message in oracle.stderr, (args, oracle.stderr)
        if paths:
            native = run(paths["raise-error"]["executable"], *args, root=root, env=env, status=status)
            assert native.stdout == stdout and native.stderr == message

    for args, stdout in [
        ((), "café\ntrue\ncleanup\ncafé\n".encode()),
        (("dynamic message",), b"dynamic message\ntrue\ncleanup\ndynamic message\n"),
        (("success",), b"cleanup\nno error\n"),
        (("math",), b"true\ncleanup\nbad argument in arithmetic expression\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeCleanup.rescued_value()", "--", *args,
                     root=root, env=env)
        assert oracle.stdout == stdout, (args, oracle.stdout)
        if paths:
            native = run(paths["cleanup-rescue-value"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout

    for failure, prefix in [
        ("case", b"no case clause matching:"),
        ("assignment", b"no match of right hand side value:"),
        ("else", b"no try clause matching:"),
        ("normal", b""),
    ]:
        for layout, displayed in [("binary", b'"bad"'), ("tuple", b'{:lost, 12, "word"}')]:
            args = (failure, layout)
            expected = b"evaluated value\n"
            if failure == "else":
                expected += b"inner cleanup\n"
            if prefix:
                expected += b"true\n" + prefix + b"\n\n    " + displayed + b"\n\n"
            else:
                expected += b"normal\n"
            expected += b"outer cleanup\n"

            oracle = run("elixir", "-r", source, "-e", "NativeCleanup.rescued_match_terms()",
                         "--", *args, root=root, env=env)
            assert oracle.stdout == expected, (args, oracle.stdout)
            if paths:
                native = run(paths["cleanup-match-terms"]["executable"], *args, root=root, env=env)
                assert native.stdout == oracle.stdout, (args, native.stdout)

    for args, stdout, message in [
        ((), b"skip\ncatch skip\ncleanup\nskipped\n", b""),
        (("retry",), b"retry\ncatch retry\ncleanup\nretrying\n", b""),
        (("normal",), b"else\ncleanup\nreturned\n", b""),
        (("raise",), b"rescue\ncleanup\nrescued\n", b""),
        (("miss",), b"miss\ncleanup\n", b"** (throw) :miss\n"),
        (("cleanup",), b"skip\ncatch skip\ncleanup\ncleanup\n", b"** (throw) :cleanup\n"),
    ]:
        status = int(bool(message))
        oracle = run("elixir", "-r", source, "-e", "NativeCleanup.caught_throw()", "--", *args,
                     root=root, env=env, status=status)
        assert oracle.stdout == stdout and message in oracle.stderr, (args, oracle.stderr)
        if paths:
            native = run(paths["cleanup-throw"]["executable"], *args, root=root, env=env, status=status)
            assert native.stdout == stdout and native.stderr == message

    for args, stdout, message in [
        ((), b"2\natom\n", b""),
        (("tuple",), b"3\natom\n", b""),
        (("binary",), b"128\natom\n", b""),
        (("café",), "café\natom\n".encode(), b""),
        (("miss",), b"", b"** (throw) {:other, <<0, 255>>}\n"),
    ]:
        status = int(bool(message))
        oracle = run("elixir", "-r", source, "-e", "NativeCleanup.caught_payload()", "--", *args,
                     root=root, env=env, status=status)
        assert oracle.stdout == stdout and message in oracle.stderr, (args, oracle.stderr)
        if paths:
            native = run(paths["cleanup-throw-payload"]["executable"], *args, root=root, env=env, status=status)
            assert native.stdout == stdout and native.stderr == message

    for mode, status, stdout, message in [
        ("exit", 0, b"2\ncleanup\ncaught exit\n", b""),
        ("throw", 0, b"cleanup\ncaught throw\n", b""),
        ("raise", 0, b"cleanup\nrescued\n", b""),
        ("ordinary", 0, b"cleanup\nelse\n", b""),
        ("miss", 1, b"cleanup\n", b"** (exit) {:unmatched, <<0, 255>>}\n"),
        ("override", 47, b"cleanup\n", b""),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeCleanup.caught_exit()", "--", mode,
                     root=root, env=env, status=status)
        assert oracle.stdout == stdout, (mode, oracle.stdout)
        assert oracle.stderr.partition(b"\n")[:2] == message.partition(b"\n")[:2], (mode, oracle.stderr)
        if paths:
            native = run(paths["cleanup-exit"]["executable"], mode, root=root, env=env, status=status)
            assert native.stdout == stdout and native.stderr == message, (mode, native.stderr)

    for reason, status, message in [
        ("normal", 0, b""),
        ("shutdown", 0, b""),
        ("other reason", 0, b""),
        ("37", 37, b""),
        ("4294967301", 5, b""),
        ("9999999999999999999999999995", 251, b""),
        ("timeout", 1, b"** (exit) time out\n"),
        ("unexpected", 1, b"** (exit) <<0, 255, 3::size(2)>>\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeCleanup.terminates()", "--", reason,
                     root=root, env=env, status=status)
        assert oracle.stdout == b"", (reason, oracle.stdout)
        assert oracle.stderr.partition(b"\n")[:2] == message.partition(b"\n")[:2], (reason, oracle.stderr)
        if paths:
            native = run(paths["terminate-exit"]["executable"], reason, root=root, env=env, status=status)
            assert native.stdout == b"" and native.stderr == message, (reason, native.stderr)


def check_conditionals(source, paths, root, env):
    suffix = b"unless branch\nright evaluated\nright\nleft\nfalse\nzero\nhigh\ntruthy number\n"
    for args, selected in [((), b"falsy\n"), (("",), b"truthy\n"), (("word",), b"truthy\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeConditionals.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == selected + suffix, (args, oracle.stdout)
        if paths:
            assert run(paths["conditionals"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    oracle = run("elixir", "-r", source, "-e", "NativeConditionals.missing()", root=root, env=env, status=1)
    assert oracle.stdout == b"before\n" and b"(CondClauseError)" in oracle.stderr
    if paths:
        native = run(paths["cond-error"]["executable"], root=root, env=env, status=1)
        assert native.stdout == oracle.stdout and b"(CondClauseError)" in native.stderr
        for name in ("conditionals", "cond-error"):
            report = json.loads((Path(paths[name]["evidence"]) / "reachability.json").read_text())
            assert "cond" in report["capabilities"]
            assert report["dependencies"] == []


def check_bindings(source, paths, root, env):
    oracle = run("elixir", "-r", source, "-e", "NativeBindings.main()", root=root, env=env)
    assert oracle.stdout == (
        b"evaluated\npayload\nrebound\ntrue\nevaluated\npayload\n"
        b"new\nnew\nold\nnew\nfirst\nsecond\nfirst\nsecond\nsecond\nsecond\nsubject\npinned\nsubject\n"
    ), oracle.stdout
    if paths:
        assert run(paths["bindings"]["executable"], root=root, env=env).stdout == oracle.stdout
    oracle = run("elixir", "-r", source, "-e", "NativeBindings.missing()", root=root, env=env, status=1)
    message = b"** (MatchError) no match of right hand side value:\n\n    :bad\n\n"
    assert oracle.stdout == b"before\n" and oracle.stderr.startswith(message)
    nested = run("elixir", "-r", source, "-e", "NativeBindings.nested_failure()", root=root, env=env, status=1)
    nested_message = b'** (MatchError) no match of right hand side value:\n\n    "mismatch"\n\n'
    assert nested.stdout == b"first\nmismatch\n" and nested.stderr.startswith(nested_message)
    if paths:
        native = run(paths["binding-error"]["executable"], root=root, env=env, status=1)
        assert native.stdout == oracle.stdout
        assert native.stderr == message
        native_nested = run(paths["nested-binding-error"]["executable"], root=root, env=env, status=1)
        assert native_nested.stdout == nested.stdout and native_nested.stderr == nested_message
        for name in ("bindings", "binding-error", "nested-binding-error"):
            report = json.loads((Path(paths[name]["evidence"]) / "reachability.json").read_text())
            assert "pattern-assignment" in report["capabilities"]
            assert report["dependencies"] == []


def check_captures(source, paths, root, env):
    prefix = b"true\nfalse\npassed\n7\nreceiver\nargument\nargument\nremote\n"
    for args, value in [((), b"pinned"), (("plain",), b"plain"), (("wrong",), b"wrong")]:
        oracle = run("elixir", "-r", source, "-e", "NativeCaptures.main()", "--", *args, root=root, env=env)
        selected = b"choose\nselected\nlater\nselected\n" if args == ("wrong",) else b"choose\nselected\nselected\n"
        assert oracle.stdout == (prefix + b"true\ninitial\n" + value
                                 + b"\ntrue\nfalse\nouter\ninner\nlater\nshorthand\ntrue\nfalse\n"
                                 + selected)
        if paths:
            native = run(paths["captures"]["executable"], *args, root=root, env=env)
            assert native.stdout == oracle.stdout
    if paths:
        evidence = Path(paths["captures"]["evidence"])
        report = json.loads((evidence / "reachability.json").read_text())
        assert report["dependencies"] == []
        assert {"function-capture", "closure", "closure-dispatch", "function-specialization"} <= report["capabilities"].keys()
        assert "NativeCaptures.other/1" in report["excluded_functions"]


def check_argument_error(source, paths, root, env):
    expected = b"keyword message\nkeyword message\nargument error\nbinary message\ncaught error\n"
    oracle = run("elixir", "-r", source, "-e", "NativeCleanup.argument_error()", root=root, env=env)
    assert oracle.stdout == expected and oracle.stderr == b"", oracle
    failure = run("elixir", "-r", source, "-e", "NativeCleanup.uncaught_argument_error()",
                  root=root, env=env, status=1)
    banner = b"** (ArgumentError) bad argument\n"
    assert failure.stdout == b"bad argument\n" and failure.stderr.startswith(banner), failure
    if paths:
        native = run(paths["argument-error"]["executable"], root=root, env=env)
        assert native.stdout == oracle.stdout and native.stderr == b"", native
        native = run(paths["uncaught-argument-error"]["executable"], root=root, env=env, status=1)
        assert native.stdout == failure.stdout and native.stderr == banner, native


def check_capture_arity(source, paths, root, env):
    for args, arity in [((), b"2"), (("closure",), b"1")]:
        oracle = run("elixir", "-r", source, "-e", "NativeCaptures.arity()", "--", *args, root=root, env=env)
        assert oracle.stdout == b"choose arity\n" + arity + b"\n0\n2\n", (args, oracle.stdout)
        if paths:
            assert run(paths["capture-arity"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    if paths:
        report = json.loads((Path(paths["capture-arity"]["evidence"]) / "reachability.json").read_text())
        assert "erlang.fun_info/2" in report["adapters"] and report["dependencies"] == []
        assert "NativeCaptures.metadata_only/2" in report["excluded_functions"]


def check_aliases(source, paths, root, env):
    prefix = b"true\n3\nfalse\ntrue\n"
    for args, matched in [((), b"true\n65\nB\n7\n7\n"), (("",), b"empty\n7\n7\n"),
                          (("Z",), b"true\n90\n\ntext record\ntext record\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativePatternAliases.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == prefix + matched, (args, oracle.stdout)
        if paths:
            assert run(paths["aliases"]["executable"], *args, root=root, env=env).stdout == oracle.stdout


def check_strict_booleans(source, paths, root, env):
    for args, expected in [((), b"right evaluated\nright\ntrue\nfalse\n"),
                           (("no",), b"false\nright evaluated\nright\ntrue\n")]:
        oracle = run("elixir", "-r", source, "-e", "NativeStrictBooleans.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == expected, oracle.stdout
        if paths:
            assert run(paths["strict"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    prefix = b"** (BadBooleanError) expected a boolean on left-side of "
    for op, args, message in [
        ("and", (), prefix + b'"and", got:\n\n    nil\n\n'),
        ("and", ("word",), prefix + b'"and", got:\n\n    "word"\n\n'),
        ("or", (), prefix + b'"or", got:\n\n    "word"\n\n'),
        ("not", (), b"** (ArgumentError) argument error\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", f"NativeStrictBooleans.invalid_{op}()", "--", *args,
                     root=root, env=env, status=1)
        assert oracle.stdout == b"before\n" and oracle.stderr.startswith(message), oracle.stderr
        if paths:
            native = run(paths[f"strict-{op}"]["executable"], *args, root=root, env=env, status=1)
            assert native.stdout == oracle.stdout and native.stderr == message


def check_tuple_unions(source, paths, root, env):
    for args, expected in [
        ((), b"tag\n1\ninner\n10\nparse error\n17\n"), (("bytes",), b"tag\n7\ninner\n9\nparsed bytes\n"),
        (("flag",), b"3\nboolean field\ninner\n10\nparse error\n17\n"),
        (("atom",), b"different shape\ninner\n10\n11\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeTupleUnions.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == expected, (args, oracle.stdout)
        if paths:
            assert run(paths["tuple-unions"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    if paths:
        evidence = Path(paths["tuple-unions"]["evidence"])
        report = json.loads((evidence / "reachability.json").read_text())
        assert "tuple-pattern-union" in report["capabilities"] and report["dependencies"] == []


def check_list_unions(source, paths, root, env):
    for args, expected in [
        ((), b"3\n1\n4\n"),
        (("bytes",), b"tag\n1\nrest\n"),
        (("argv", "x", "y"), b"argv\n2\nlong remainder\n"),
        (("argv",), b"argv\n0\nempty remainder\n"),
        (("empty",), b"empty\n"),
        (("atom",), b"not a list\n"),
        (("repeat",), b"repeated pair\n"),
    ]:
        oracle = run("elixir", "-r", source, "-e", "NativeListUnions.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == expected, (args, oracle.stdout)
        if paths:
            assert run(paths["list-unions"]["executable"], *args, root=root, env=env).stdout == oracle.stdout
    if paths:
        evidence = Path(paths["list-unions"]["evidence"])
        report = json.loads((evidence / "reachability.json").read_text())
        assert "list-pattern-union" in report["capabilities"] and report["dependencies"] == []


def check_apply(source, paths, root, env):
    oracle = ("elixir", "-r", source, "-e", "NativeApplyProbe.main()", "--")
    for args, expected in [
        ((), b"empty\n13\n27\n5\n"),
        (("candidate",), b"empty\n"),
        (("one",), b"5\n"), (("two",), b"11\n"),
        (("text",), b"text\n"), (("number",), b"12\n"),
        (("range",), b"4,2,0\n"),
        (("bytes",), b"bytes!\n"),
    ]:
        beam = run(*oracle, *args, root=root, env=env)
        assert beam.stdout == expected, (args, beam)
        if paths:
            native = run(paths["apply"]["executable"], *args, root=root, env=env)
            assert native.stdout == beam.stdout and native.stderr == b"", (args, native)

    range_error = b"** (ArgumentError) ranges (first..last//step) expect both sides to be integers and the step to be a non-zero integer, got: "
    for arg, message in [
        ("missing", b"** (BadArityError) &:erlang.integer_to_binary/1 with arity 1 called with no arguments"),
        ("extra", b"** (BadArityError) &:erlang.integer_to_binary/1 with arity 1 called with 2 arguments (3, 21)"),
        ("invalid", b'** (BadFunctionError) expected a function, got: "not callable"'),
        ("zero-step", range_error + b"2..5//0"),
        ("float-step", range_error + b"2..5//1.5"),
        ("nonbinary", b"** (ArgumentError) construction of binary failed: segment 1 of type 'binary': expected a binary but got: :nonbinary"),
    ]:
        beam = run(*oracle, arg, root=root, env=env, status=1)
        assert beam.stdout == b"" and message in beam.stderr.splitlines(), (arg, beam)
        if paths:
            native = run(paths["apply"]["executable"], arg, root=root, env=env, status=1)
            assert native.stdout == b"" and native.stderr == message + b"\n", (arg, native)


def check_recursive_maps(source, paths, root, env):
    for count in (0, 1, 50):
        for mode, expected in [
            ("inferred", f"true\ntrue\n{count + 1}\n"),
            ("declared", f"base\n0\n{count}\n{count + 1}\n"),
        ]:
            args = (mode, str(count))
            beam = run("elixir", "-r", source, "-e", "NativeRecursiveMaps.main()", "--", *args, root=root, env=env)
            assert beam.stdout == expected.encode() and beam.stderr == b"", beam
            if paths:
                native = run(paths["recursive-maps"]["executable"], *args, root=root, env=env)
                assert native.stdout == beam.stdout and native.stderr == b"", native
    if paths:
        application = paths["recursive-maps"]
        report = json.loads((Path(application["evidence"]) / "reachability.json").read_text())
        assert {"NativeRecursiveMaps.entries/1", "NativeRecursiveMaps.frames/2"} <= report["functions"].keys()


def check_cond_scope(source, paths, root, env):
    cases = [
        ("first", "", b'first\n{:first, "outer"}\nouter\n'),
        ("first", "é漢", b'first\n{:first, "outer"}\nouter\n'),
        ("binding", "é漢", b"first\nsize\n{:size, 5}\nouter\n"),
        ("binding", "", b'first\nsize\nbinding\n{:binding, "inner"}\nouter\n'),
        ("fallback", "", b'first\nsize\nbinding\n{:fallback, "outer"}\nouter\n'),
    ]
    for mode, text, expected in cases:
        args = (mode, text)
        oracle = run("elixir", "-r", source, "-e", "NativeCondScope.main()", "--", *args, root=root, env=env)
        assert oracle.stdout == expected and oracle.stderr == b"", oracle
        if paths:
            native = run(paths["cond-scope"]["executable"], *args, root=root, env=env)
            assert native.stdout == expected and native.stderr == b"", native


def check_function_clause_rescue(source, paths, root, env):
    command = ("elixir", "-r", source, "-e", "NativeFunctionClauseRescue.main()", "--")
    for mode, value, expected in [
        ("named", "allowed", b"accepted\n"),
        ("quoted", "allowed", b"quoted accepted\n"),
        ("builtin", "2", b"value,value\n"),
        ("named", "missing", b"no function clause matching in NativeFunctionClauseRescue.choose/2\n2\n"),
        ("quoted", "missing", b'no function clause matching in NativeFunctionClauseRescue."named choice"/1\n1\n'),
        ("builtin", "-1", b"no function clause matching in List.duplicate/2\n2\n"),
        ("invalid", "value", b"no function clause matching in NativeFunctionClauseRescue.attempt/2\n2\n"),
    ]:
        oracle = run(*command, mode, value, root=root, env=env)
        assert oracle.stdout.endswith(expected) and oracle.stderr == b"", (mode, value, oracle)
        if expected.startswith(b"no function clause"):
            assert oracle.stdout.startswith(b"%FunctionClauseError{module: "), oracle
        if paths:
            native = run(paths["function-clause-rescue"]["executable"], mode, value, root=root, env=env)
            assert native.stdout == oracle.stdout and native.stderr == b"", (mode, value, native)


def check_guard_coverage(source, paths, work, env):
    cases = {
        ("main", "guard-coverage"): {"binary": b"caf\xc3\xa9\n", "atom": b"selected\n", "integer": b"25\n"},
        ("aliases", "guard-aliases"): {"binary": b"caf\xc3\xa9\n", "atom": b"selected\n", "integer": b"25\n25\n"},
        ("overlap", "guard-overlap"): {"binary": b"caf\xc3\xa9\n", "integer": b"25\n", "positive": b"positive\n"},
    }
    for (entry, fixture), inputs in cases.items():
        command = ["elixir", "-r", source, "-e", f"NativeGuardCoverage.{entry}()", "--"]
        for mode, expected in inputs.items():
            args = (mode, "  café  ")
            oracle = run(*command, *args, root=work, env=env)
            assert oracle.stdout == expected, (entry, args, oracle)
            if paths:
                native = run(paths[fixture]["executable"], *args, root=work, env=env)
                assert native.stdout == oracle.stdout and native.stderr == b"", (oracle, native)


def check_raw_catch(source, paths, root, env):
    def compare(entry, name, arguments, expected, status=0, banner=b""):
        oracle = run("elixir", "-r", source, "-e", f"NativeRawCatch.{entry}()", "--",
                     *arguments, root=root, env=env, status=status)
        assert oracle.stdout == expected, (entry, arguments, oracle)
        if paths:
            native = run(paths[name]["executable"], *arguments, root=root, env=env, status=status)
            assert native.stdout == expected and native.stderr.startswith(banner), (entry, arguments, native)
            if status == 0:
                assert native.stderr == oracle.stderr == b"", (native, oracle)

    cases = [
        ("raised", b'%RuntimeError{message: "explicit error"}\n'),
        ("argument", b'%ArgumentError{message: "explicit argument"}\n'),
        ("thrown", b"thrown\n"),
        ("exited", b"exited\n"),
        ("cond", b":cond_clause\n"),
        ("function", b":function_clause\n"),
        ("division", b":badarith\n"),
        ("case", b'{:case_clause, "other"}\n'),
        ("assignment", b'{:badmatch, {:error, "other"}}\n'),
        ("other", b"other\n"),
    ]
    for mode in ("catch", "protected"):
        for failure, value in cases:
            if mode == "protected" and failure == "raised":
                value = b"rescued\n"
            compare("main", "raw-catch", (mode, failure), value + b"cleanup\n")
    compare("narrow", "narrowed-catch", ("case",), b"caught other\nnarrow cleanup\n")
    compare("narrow", "narrowed-catch", ("cond",), b"narrow cleanup\n", 1, b"** (CondClauseError)")
    compare("narrow", "narrowed-catch", ("other",), b"other\nnarrow cleanup\n")
    for failure, value in [
        ("raised", b'error\n%RuntimeError{message: "explicit error"}\n'),
        ("thrown", b"throw\n:signal\n"),
        ("exited", b"exit\n:signal\n"),
        ("assignment", b'error\n{:badmatch, {:error, "other"}}\n'),
    ]:
        compare("dynamic", "dynamic-catch", (failure,), value)


if __name__ == "__main__":
    fixtures = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix="exnative-case-") as scratch:
        root = Path(scratch)
        env = {"PATH": os.environ["PATH"], "HOME": str(root), "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2"}
        check(fixtures / "case.ex", paths, root, env)
        check_map_errors(fixtures / "case.ex", paths, root, env)
        check_function_clauses(fixtures / "functions.ex", paths, root, env)
        check_list_patterns(fixtures / "lists.ex", paths, root, env)
        check_map_patterns(fixtures / "maps.ex", paths, root, env)
        check_with(fixtures / "with.ex", paths, root, env)
        check_cleanup(fixtures / "cleanup.ex", paths, root, env)
        check_argument_error(fixtures / "cleanup.ex", paths, root, env)
        check_type_guards(fixtures / "guards.ex", paths, root, env)
        check_conditionals(fixtures / "conditionals.ex", paths, root, env)
        check_function_clause_rescue(fixtures / "function-clause.ex", paths, root, env)
        check_raw_catch(fixtures / "raw-catch.ex", paths, root, env)
        check_guard_coverage(fixtures / "guard-coverage.ex", paths, root, env)
        check_cond_scope(fixtures / "conditionals.ex", paths, root, env)
        check_bindings(fixtures / "bindings.ex", paths, root, env)
        check_captures(fixtures / "captures.ex", paths, root, env)
        check_apply(fixtures / "apply.ex", paths, root, env)
        check_capture_arity(fixtures / "captures.ex", paths, root, env)
        check_aliases(fixtures / "aliases.ex", paths, root, env)
        check_strict_booleans(fixtures / "strict-booleans.ex", paths, root, env)
        check_tuple_unions(fixtures / "tuple-unions.ex", paths, root, env)
        check_recursive_maps(fixtures / "recursive-maps.ex", paths, root, env)
        check_list_unions(fixtures / "list-unions.ex", paths, root, env)
    print("Ordered matches, with, guards, booleans, and bindings passed")
