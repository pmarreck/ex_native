import json
from itertools import chain, groupby, product
import math
import os
import re
from pathlib import Path
import random
import subprocess
import sys
import tempfile


DESCENDING_WARNING = (
    b"warning: Range.new/2 and first..last default to a step of -1 when last < first. "
    b"Use Range.new(first, last, -1) or first..last//-1, or pass 1 if that was your intention"
)


def run(command, root, env):
    result = subprocess.run(command, cwd=root, env=env, capture_output=True, timeout=30)
    assert result.returncode == 0, (command, result.stderr.decode(errors="replace"))
    return result


def lines(items):
    return b"".join(f"{item}\n".encode() for item in items)


def fibonacci(index):
    current, next_value = 0, 1
    for _ in range(index):
        current, next_value = next_value, current + next_value
    return current


def compare(source, paths, root, env, entry, arguments, expected, warning=None, module="NativeSnippetWorkloads"):
    oracle = run(["elixir", "-r", source, "-e", f"{module}.{entry}()", "--", *arguments], root, env)
    assert oracle.stdout == expected, (entry, arguments, oracle.stdout)
    if warning:
        assert oracle.stderr.splitlines().count(warning) == 1, oracle.stderr
    else:
        assert oracle.stderr == b"", oracle.stderr

    if paths:
        native = run([paths[entry]["executable"], *arguments], root, env)
        assert native.stdout == oracle.stdout, (entry, arguments, native.stdout)
        assert native.stderr == (warning + b"\n" if warning else b""), native.stderr


def check(source, paths, root, env):
    def compare_entry(entry, arguments, expected, warning=None):
        compare(source, paths, root, env, entry, arguments, expected, warning)

    integers = [-257, -256, -1, 255, 256, 257, 2**130 + 253]
    counts = lines((number & 255).bit_count() for number in list(range(256)) + integers)
    compare_entry("population", tuple(map(str, integers)), counts)

    words = ("", "Peter", "café", "👩‍🔬", "a b")
    inputs = [bytes([0, 255, 128, 65]), *(word.encode() for word in words)]
    reversed_bytes = b"".join(lines([len(data), *reversed(data)]) for data in inputs)
    compare_entry("reverse", words, reversed_bytes)

    for arguments, greeting in [((), "Hello, Sean, Steve"), (("es", "Ana", "Mañana"), "Hola, Ana, Mañana"),
                                (("en",), "Hello, ")]:
        compare_entry("greet", arguments, lines([greeting, "Hello, Ada"]))

    compare_entry("repeat_values", (), b"repeat\n" * 3 + b"3\n")
    compare_entry("repeat_values", ("1", "5"), b"repeat\n1\n" + b"repeat\n" * 5 + b"5\n")
    descending = b"".join(b"repeat\n" * count + lines([count]) for count in [2, 4, 3])
    compare_entry("repeat_values", ("0", "-2", "3"), descending, DESCENDING_WARNING)

    indexes = [0, 1, 2, 10, 93, 250, 1024]
    pairs = lines(value for index in indexes for value in [fibonacci(index)] * 2)
    compare_entry("fibonacci", tuple(map(str, indexes)), pairs)

    for rounds in [0, 1, 256, 1234]:
        count = sum((number & 255).bit_count() for number in range(1, rounds + 1))
        compare_entry("population_benchmark", (str(rounds),), lines([count]))

    compare_entry("population_warmed", ("10", "256"), lines([17, 1024]))

    if paths:
        reports = {
            name: json.loads((Path(application["evidence"]) / "reachability.json").read_text())
            for name, application in paths.items()
        }
        assert "Population.count/1" in reports["population"]["functions"]
        assert "StringReverser.reverse/1" in reports["reverse"]["functions"]
        assert "Greeter.hello/1" in reports["greet"]["functions"]
        assert {"Fib.run_recursive/1", "Fib.run_enumerative/1"} <= reports["fibonacci"]["functions"].keys()
        assert {"range-construction", "for-range"} <= reports["repeat_values"]["capabilities"].keys()
        for name in ("reverse", "greet"):
            assert reports[name]["dependencies"] == [], (name, reports[name]["dependencies"])


def check_maze(source, paths, root, env):
    for width, height, expected in [
        ("1", "1", b"+---+\n|   |\n+---+\n"),
        ("2", "2", b"+---+---+\n|       |\n+   +---+\n|   |   |\n+---+---+\n"),
        ("3", "3", b"+---+---+---+\n|       |   |\n+   +---+---+\n|   |   |   |\n+---+   +---+\n|   |   |   |\n+---+---+---+\n"),
    ]:
        arguments = [width, height]
        oracle = run(["elixir", "-r", source, "-e", "Maze.render_fixture()", "--", *arguments], root, env)
        assert oracle.stdout == expected, (arguments, oracle.stdout)
        if paths:
            native = run([paths["maze-render"]["executable"], *arguments], root, env)
            assert native.stdout == oracle.stdout and native.stderr == b"", native

    for text, count, expected in [
        ("é+", 5, b"\xc3\xa9+" * 5 + b"\n"),
        ("x", 0, b"\n"),
        ("x", 1, b"x\n"),
        ("", 2**64 - 1, b"\n"),
        ("x", -1, b"** (ArgumentError) errors were found at the given arguments:"),
        ("x", 2**64 - 1, b"** (SystemLimitError) a system limit has been reached"),
        ("", 2**80, b"** (ArgumentError) argument error"),
    ]:
        arguments = [text, str(count)]
        commands = [["elixir", "-r", source, "-e", "Maze.repeat_fixture()", "--", *arguments]]
        if paths:
            commands.append([paths["duplicate"]["executable"], *arguments])
        for command in commands:
            if expected.startswith(b"** "):
                result = subprocess.run(command, cwd=root, env=env, capture_output=True, timeout=30)
                assert result.returncode == 1 and result.stdout == b"", result
                banners = [line for line in result.stderr.splitlines() if line.startswith(b"** ")]
                assert banners == [expected], result
                if count < 0:
                    assert b"  * 2nd argument: out of range" in result.stderr, result
            else:
                assert run(command, root, env).stdout == expected, arguments

    if paths:
        report = json.loads((Path(paths["maze-render"]["evidence"]) / "reachability.json").read_text())
        assert "Maze.get/3" in report["functions"], report["functions"]
        assert {"enum-each", "enum-map", "enum-map-join", "binary-assembly", "binary-copy"} <= report["capabilities"].keys()

    for rounds in (0, 1, 5):
        checksum = sum(
            41 * (4 * (20 + index % 3) + 1)
            + 21 * (ord("+") + ord("-"))
            + 20 * (ord("|") + ord(" "))
            - (ord("-") - ord(" ") if index % 2 == 0 else 0)
            for index in range(1, rounds + 1)
        )
        arguments = [str(rounds)]
        oracle = run(["elixir", "-r", source, "-e", "Maze.benchmark()", "--", *arguments], root, env)
        assert oracle.stdout == lines(["ready", checksum]), (rounds, oracle.stdout)
        if paths:
            native = run([paths["maze-render-benchmark"]["executable"], *arguments], root, env)
            assert native.stdout == oracle.stdout and native.stderr == b"", native


def check_additional(source, paths, root, env):
    def compare_entry(entry, arguments, expected):
        compare(source, paths, root, env, entry, arguments, expected, module="NativeAdditionalSnippets")

    for limit in (1, 20, 40):
        labels = []
        for number in range(1, limit + 1):
            label = ("fizz" if number % 3 == 0 else "") + ("buzz" if number % 5 == 0 else "")
            labels.append(label or number)
        compare_entry("fizzbuzz", [str(limit)], lines(labels))

    for number in (0, 1, 21, 35):
        compare_entry("factorial", [str(number)], lines([math.factorial(number)]))
        compare_entry("plain_factorial", [str(number)], lines([math.factorial(number)]))
        compare_entry("fixed_factorial", [str(number)], lines([math.factorial(number)]))

    for first, second, distance in [("", "abc", 3), ("abc", "ab", 1), ("cab", "acb", 1),
                                    ("café", "cafe", 1), ("kitten", "sitting", 3)]:
        compare_entry("damerau", [first, second], lines([distance]))

    for values in [(), (7,), (6, 2, 4, 4, 3, 1), (2**100, 0, 7, -(2**100), 7)]:
        compare_entry("quicksort", [str(value) for value in values], lines(sorted(values)))

    divided = [
        (1, (6, 2, 4, 4, 3, 1), [[1, 3, 4, 4, 2, 6]]),
        (2, (6, 2, 4, 4, 3, 1), [[1, 4, 2], [3, 4, 6]]),
        (3, (6, 2, 4, 4, 3, 1), [[1, 6], [3, 2], [4, 4]]),
        (7, (6, 2, 4, 4, 3, 1), [[], [1], [3], [4], [4], [2], [6]]),
        (2, (), [[], []]),
        (1, (2**100, -(2**100)), [[-(2**100), 2**100]]),
    ]
    for count, values, buckets in divided:
        expected = b"".join(b"bucket\n" + lines(bucket) for bucket in buckets)
        compare_entry("collection_division", list(map(str, (count, *values))), expected)

    for base, exponent in [(0, 0), (0, 4), (2, 180), (-3, 17), (123, 69), (2**70 + 1, 7)]:
        compare_entry("integer_power", [str(base), str(exponent)], lines([pow(base, exponent)]))

    fields = lines(["T" * 30, "A" * 30, "L" * 30, "2026", "C" * 30])
    for audio in ["a", "musique", "音楽" * 30]:
        compare_entry("id3", [audio], fields)

    compare_entry("ordered", [], b"true\ntrue\nfalse\n")
    for number, expected in [(1, b"true\n"), (3, b"false\n"), (2**100, b"true\n"), (2**100 + 1, b"false\n")]:
        compare_entry("power_of_two", [str(number)], expected)
    compare_entry("returning", [], b"3\n3\n")
    for shift, text, expected in [(27, "abc XYZ! é", "zab XYZ! é"), (-1, "az", "ba"), (2**100, "az", "kj"), (0, "", "")]:
        compare_entry("caesar", [str(shift), text], lines([expected]))
    compare_entry("uuid", ["123e4567-e89b-12d3-a456-426652340000",
                           "123E4567-E89B-12D3-A456-426652340000",
                           "123e4567e89b12d3a456-426652340000",
                           "123e4567-e89b-12d3-a456-42665234000x",
                           "123e4567-e89b-12d3-a456-42665234000é", ""],
                  b"true\ntrue\nfalse\nfalse\nfalse\nfalse\n")


def check_functional_fizzbuzz(source, paths, root, env):
    oracle = ["elixir", "-r", source, "-e", "NativeFunctionalFizzbuzz.main()", "--"]
    native = [paths["functional_fizzbuzz"]["executable"]] if paths else None
    for args, limit in [((), 15), (("0",), 0), (("1",), 1), (("5",), 5), (("300",), 300)]:
        words = []
        for value in range(1, limit + 1):
            word = ("Fizz" if value % 3 == 0 else "") + ("Buzz" if value % 5 == 0 else "")
            words.append(word or str(value))
        expected = lines(words) + b"\n"
        beam = run([*oracle, *args], root, env)
        assert beam.stdout == expected, (args, beam)
        if native:
            built = run([*native, *args], root, env)
            assert built.stdout == beam.stdout and built.stderr == beam.stderr, (args, built)


def check_rle(source, paths, root, env):
    oracle = ["elixir", "-r", source, "-e", "NativeRle.main()", "--"]
    native = [paths["rle"]["executable"]] if paths else None
    seed = random.Random(2026)
    cases = [
        [], [1], [1, 2, 2, 3, 3, 3, 3, 4, 5, 6, 6, 7, 8, 7, 8, 8, 8, 9, 10],
        [0] * 5000, [-1, 0] * 300, [seed.randrange(-7, 8) for _ in range(800)],
    ]
    for values in cases:
        arguments = list(map(str, values))
        runs = []
        for value, group in groupby(values):
            count = sum(1 for _ in group)
            runs.append(str(value) if count == 1 else f"{value}:{count}")
        expected = lines(["encoded", *runs, "decoded", *arguments])
        beam = run([*oracle, *arguments], root, env)
        assert beam.stdout == expected and beam.stderr == b"", (len(values), beam)
        if native:
            built = run([*native, *arguments], root, env)
            assert built.stdout == beam.stdout and built.stderr == beam.stderr, (len(values), built)


def check_regex_exercise(source, paths, root, env):
    beam = ["elixir", "-r", source, "-e", "NativeRegexExercise.main()", "--"]
    native = [paths["regex_exercise"]["executable"]] if paths else None
    cases = [
        ("/abc/", "abc", True), ("/a/", "abc", True),
        ("/fox/", "the quick brown fox", True), ("/a/", "a", True), ("/a/", "b", False),
        ("/ab?c/", "abc", True), ("/ab?c/", "ac", True),
        ("/ab+c/", "ac", False), ("/ab+c/", "abc", True), ("/ab+c/", "abbbc", True),
        ("/ab+/", "abbb", True), ("/ab*c/", "ac", True), ("/ab*c/", "abc", True),
        ("/ab*c/", "abbbc", True), ("/abb*/", "abbb", True),
        ("/.Rc/", "aRc", True), ("/a.c/", "aRc", True), ("/aR./", "aRc", True),
        ("/a[bc]d/", "acd", True), ("/a[bc]d/", "abd", True), ("/a[bc]d/", "aed", False),
        ("/[αβ]z/", "βz", True), ("/[αβ]z/", "δz", False),
    ]
    for pattern, text, matched in cases:
        expected = b"[]\n" if matched else b"false\n"
        reference = run([*beam, pattern, text], root, env)
        assert reference.stdout == expected and reference.stderr == b"", (pattern, text, reference)
        if native:
            built = run([*native, pattern, text], root, env)
            assert built.stdout == reference.stdout and built.stderr == reference.stderr, (pattern, text, built)

    debug = b"Beginning regex context\nDefault match on character a in both regex and string\n"
    debug += b"Ending regex context\nNo regex context left. Returning matches\n[]\n"
    commands = [beam, native] if native else [beam]
    for command in commands:
        result = run([*command, "debug", "/a/", "a"], root, env)
        assert result.stdout == debug and result.stderr == b"", result
        for pattern, message in [
            ("ab", b"no regex state to match on (missing / at start and/or end)"),
            ("/[]/", b"empty character set"),
            ("/[a", b"unterminated character set"),
        ]:
            result = subprocess.run(
                [*command, pattern, "ab"], cwd=root, env=env, capture_output=True, timeout=30,
            )
            banners = [line for line in result.stderr.splitlines() if line.startswith(b"** ")]
            assert result.returncode == 1 and result.stdout == b"", (pattern, result)
            assert banners == [b"** (RuntimeError) " + message], (pattern, result)


def check_random(source, paths, root, env):
    oracle = ["elixir", "-r", source, "-e", "NativeRandomFixture.main()", "--"]
    native = [paths["random"]["executable"]] if paths else None
    for seed in [
        (11, 22, 33, 87),
        (0, 0, 0, 1),
        (-11, 2**95 + 2, -(2**123) + 5, 2**90 + 4),
        (2**31, -1, 2**32 - 1, 24),
    ]:
        arguments = list(map(str, seed))
        beam = run([*oracle, *arguments], root, env)
        if seed == (11, 22, 33, 87):
            assert beam.stdout == (
                b"undefined\n34\n39\n61\n12\n46\n19339,8700,18080\n"
                b"3,2,4,1,0,6,7,5\n2,0,4,1,6,7,5,3\n1,4,7,5,0,3,6,2\n6,1,4,0,2,5,7,3\n"
            ), beam
        if native:
            built = run([*native, *arguments], root, env)
            assert built.stdout == beam.stdout and built.stderr == b"", (seed, beam, built)
    for command in [oracle, native] if native else [oracle]:
        raw = run([*command, "unseeded"], root, env).stdout.strip()
        assert sorted(map(int, raw.split(b","))) == list(range(8)), raw
        assert run([*command, "extrema"], root, env).stdout == b"true\n" * 5
        for upper, banner in [
            (0, b"** (FunctionClauseError) no function clause matching in :random.uniform/1"),
            (2**1200, b"** (ArithmeticError) bad argument in arithmetic expression"),
        ]:
            result = subprocess.run(
                [*command, "11", "22", "33", str(upper)], cwd=root, env=env,
                capture_output=True, timeout=30,
            )
            assert result.returncode == 1 and result.stdout == b"undefined\n", result
            assert [line.rstrip() for line in result.stderr.splitlines() if line.startswith(b"** ")] == [banner], result.stderr
    if native:
        result = subprocess.run(
            ["exn", "check", source, "--entry", "NativeRandomFixture.returned_state/0", "--native", "--diagnostics", "json"],
            cwd=root, env=env, capture_output=True, timeout=30,
        )
        assert result.returncode == 1, result
        diagnostic = json.loads(result.stderr.splitlines()[-1])
        assert diagnostic["code"] == "EXN-UNSUPPORTED" and "discarding" in diagnostic["message"], diagnostic


def check_maze_generation(source, paths, root, env):
    oracle = ["elixir", "-r", source, "-e", "NativeMazeGeneration.main()", "--"]
    native = [paths["maze_generation"]["executable"]] if paths else None
    for width, height, seed in [
        (1, 1, (1454, 367294, 550155)),
        (2, 7, (1454, 367294, 550155)),
        (5, 5, (1454, 367294, 550155)),
        (7, 4, (-1, 0, 99)),
        (20, 20, (2**100, -(2**93), 99)),
    ]:
        arguments = list(map(str, (width, height, *seed)))
        beam = run([*oracle, *arguments], root, env)
        if native:
            built = run([*native, *arguments], root, env)
            assert built.stdout == beam.stdout and built.stderr == b"", (arguments, beam, built)
        rows = beam.stdout.splitlines()
        assert len(rows) == height * 2 + 1
        assert all(len(row) == width * 4 + 1 for row in rows)
        assert rows[0] == rows[-1] == b"+---" * width + b"+"
        assert all(row.startswith(b"|") and row.endswith(b"|") for row in rows[1::2])
        neighbors = {(x, y): set() for y in range(height) for x in range(width)}
        def connect(first, second):
            neighbors[first].add(second)
            neighbors[second].add(first)
        for x, y in neighbors:
            if x + 1 < width and rows[2 * y + 1][4 * x + 4] == ord(" "):
                connect((x, y), (x + 1, y))
            if y + 1 < height and rows[2 * y + 2][4 * x + 1] == ord(" "):
                connect((x, y), (x, y + 1))
        assert sum(map(len, neighbors.values())) == (width * height - 1) * 2
        pending = [(0, 0)]
        visited = set()
        while pending:
            current = pending.pop()
            if current not in visited:
                visited.add(current)
                pending.extend(neighbors[current] - visited)
        assert visited == neighbors.keys(), arguments
    if paths:
        evidence = Path(paths["maze_benchmark"]["evidence"])
        generated = (evidence / "main.rs").read_text()
        declarations = re.findall(r"^(?:type|enum) (Shape[0-9]+)\b", generated, re.MULTILINE)
        assert len(declarations) > 10
        references = re.findall(r"\bShape[0-9]+\b", generated)
        orphaned = [name for name in declarations if references.count(name) == 1]
        assert not orphaned, orphaned
        beam = ["elixir", "-r", source, "-e", "NativeMazeGeneration.benchmark()", "--"]
        for arguments in [("0",), ("1",), ("3",), ("3", "20")]:
            expected = run([*beam, *arguments], root, env)
            for build in ("maze_benchmark", "maze_benchmark_fast"):
                executable = paths[build]["executable"]
                actual = run([executable, *arguments], root, env)
                assert actual.stdout == expected.stdout and actual.stderr == b"", (arguments, expected, actual)


def check_resource_stream(source, paths, root, env):
    elixir = ["elixir", "-r", source, "-e", "NativeResourceStream.main()", "--"]
    native = [paths["stream_resource"]["executable"]] if paths else None
    constructed = b"constructed\n"
    started = constructed + b"start\n"
    two_steps = started + b"next\n0\nnext\n1\n"
    three_steps = two_steps + b"next\n2\n"
    exhausted = three_steps + b"next\n3\ncleanup\n99\n"
    all_items = b"10\n11\n20\n"
    huge = str(2**100)
    cases = [
        (("layouts",), b"true\n2\n2\ntrue\n"),
        (("take", "ok", "0"), constructed),
        (("take", "start", "0"), constructed),
        (("take", "ok", "1"), two_steps + b"cleanup\n2\n10\n"),
        (("take", "ok", "2"), two_steps + b"cleanup\n2\n10\n11\n"),
        (("take", "ok", "3"), three_steps + b"cleanup\n3\n" + all_items),
        (("take", "ok", "-2"), exhausted + b"11\n20\n"),
        (("fetch", "ok", "0"), two_steps + b"cleanup\n2\n10\n"),
        (("fetch", "ok", "1"), two_steps + b"cleanup\n2\n11\n"),
        (("fetch", "ok", "2"), three_steps + b"cleanup\n3\n20\n"),
        (("fetch", "ok", "-1"), exhausted + b"20\n"),
        (("fetch", "ok", "-2"), exhausted + b"11\n"),
    ]
    cases.extend((("take", "ok", bound), exhausted + all_items) for bound in ("4", "-9", huge, f"-{huge}"))
    cases.extend((("fetch", "ok", bound), exhausted + b"missing\n") for bound in ("3", "-4", huge, f"-{huge}"))
    for base, count in [(2, 8), (3, 10), (7, 10), (2**65 + 1, 4), (3, 0)]:
        fractions = []
        for index in range(1, count + 1):
            numerator, denominator = 0, 1
            while index:
                index, digit = divmod(index, base)
                numerator = numerator * base + digit
                denominator *= base
            fractions.extend([numerator, denominator])
        cases.append((("halton", str(base), str(count)), lines(fractions)))

    for args, expected in cases:
        oracle = run([*elixir, *args], root, env)
        assert oracle.stdout == expected and oracle.stderr == b"", (args, oracle)
        if native:
            actual = run([*native, *args], root, env)
            assert actual.stdout == expected and actual.stderr == b"", (args, actual)

    for args, printed, error in [
        (("take", "start", "1"), started, b"** (RuntimeError) start failed\n"),
        (("take", "next", "1"), two_steps + b"cleanup\n1\n", b"** (RuntimeError) next failed\n"),
        (("fetch", "next", "2"), two_steps + b"cleanup\n1\n", b"** (RuntimeError) next failed\n"),
        (("take", "after", "1"), two_steps + b"cleanup\n2\n", b"** (RuntimeError) cleanup failed\n"),
        (("fetch", "after", "9"), exhausted, b"** (RuntimeError) cleanup failed\n"),
        (("take", "both", "1"), two_steps + b"cleanup\n1\n", b"** (RuntimeError) cleanup failed\n"),
        (("take", "invalid", "1"), two_steps + b"cleanup\n99\n",
         b"** (Protocol.UndefinedError) protocol Enumerable not implemented for Atom\n\nGot value:\n\n    :invalid\n"),
    ]:
        for command in [elixir, native] if native else [elixir]:
            result = subprocess.run([*command, *args], cwd=root, env=env, capture_output=True, timeout=30)
            assert result.returncode == 1 and result.stdout == printed, (args, result)
            assert result.stderr.startswith(error), (args, result.stderr)


def check_stream_unfold(source, paths, root, env):
    beam = ["elixir", "-r", source, "-e", "NativeStreamUnfold.main()", "--"]
    native = [paths["stream_unfold"]["executable"]] if paths else None
    counts = (0, 1, 8, 50, 100)
    fib = lines(",".join(str(fibonacci(index)) for index in range(1, count + 1)) for count in counts)
    setup = b"seed\ncallback\nconstructed\ntrue\n"
    all_steps = b"0\n1\n2\n3\n"
    for command, args, expected in [
        ("fib", list(map(str, counts)), fib),
        ("take", ["0"], setup + b"taken\n\n"),
        ("take", ["2"], setup + b"0\n1\ntaken\n10,11\n"),
        ("take", ["8"], setup + all_steps + b"taken\n10,11,12\n"),
        ("take", ["-2"], setup + all_steps + b"taken\n11,12\n"),
        ("take", [str(-(2**90))], setup + all_steps + b"taken\n10,11,12\n"),
        ("fetch", ["1"], setup + b"0\n1\n11\n"),
        ("fetch", ["3"], setup + all_steps + b"missing\n"),
        ("fetch", ["-2"], setup + all_steps + b"11\n"),
        ("fetch", ["-4"], setup + all_steps + b"missing\n"),
        ("layouts", [], b"a,1,2\n"),
        ("arity", ["1"], b"unmatched\nfalse\ntrue\nfalse\n"),
        ("arity", ["2"], b"matched\ntrue\nfalse\nfalse\n"),
        ("arity", [str(2**90)], b"unmatched\nfalse\nfalse\nfalse\n"),
    ]:
        oracle = run([*beam, command, *args], root, env)
        assert oracle.stdout == expected and oracle.stderr == b"", (command, args, oracle)
        if native:
            actual = run([*native, command, *args], root, env)
            assert actual.stdout == expected and actual.stderr == b"", (command, args, actual)
    for command in [beam, native] if native else [beam]:
        for args, output, error in [
            (["invalid"], b"", b"** (CaseClauseError) no case clause matching:\n\n    {:invalid}"),
            (["arity", "-1"], b"unmatched\n", b"** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: out of range"),
            (["arity-type", "bad"], b"", b"** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: not an integer"),
        ]:
            result = subprocess.run([*command, *args], cwd=root, env=env, capture_output=True, timeout=30)
            assert result.returncode == 1 and result.stdout == output, result
            assert result.stderr.startswith(error), result.stderr


def check_stream_iterate(source, paths, root, env):
    elixir = ["elixir", "-r", source, "-e", "NativeStreamIterate.main()", "--"]
    native = [paths["stream_iterate"]["executable"]] if paths else None
    indexes = (0, 1, 12, 93, 100, 1000)
    setup = b"seed\ncallback\nconstructed\ntrue\n2\ntrue\n10\n"
    for args, expected in [
        (("fib", *map(str, indexes)), lines(map(fibonacci, indexes))),
        (("effects", "0"), setup + b"taken\nnext\nnext\n12\n"),
        (("effects", "1"), setup + b"taken\n10\nnext\nnext\n12\n"),
        (("effects", "4"), setup + b"next\nnext\nnext\ntaken\n10\n11\n12\n13\nnext\nnext\n12\n"),
        (("layouts",), b"true\n"),
    ]:
        oracle = run([*elixir, *args], root, env)
        assert oracle.stdout == expected and oracle.stderr == b"", (args, oracle)
        if native:
            actual = run([*native, *args], root, env)
            assert actual.stdout == expected and actual.stderr == b"", (args, actual)
    for operation in ("take", "fetch"):
        for command in [elixir, native] if native else [elixir]:
            result = subprocess.run([*command, "negative", operation], cwd=root, env=env,
                                    capture_output=True, timeout=30)
            assert result.returncode == 1 and result.stdout == b"0\n1\n2\n", (operation, result)
            assert result.stderr.startswith(b"** (RuntimeError) past boundary\n"), result.stderr


def check_sparkline(source, paths, root, env):
    elixir = ["elixir", "-r", source, "-e", "NativeFloatParse.main()", "--"]
    native = [paths["sparkline"]["executable"]] if paths else None
    largest = int(float("1.7976931348623157e308"))
    for args, expected in [
        (("sparkline", "1 2 3", "0.1,1e0,2.5", "-3 -2 -1 0 1 2 3", "1,100,2,50,80"),
         lines(["▁▅█", "▁▄█", "▁▂▃▅▆▇█", "▁█▁▄▇"])),
        (("parse", "", ".5", "-0", "1.e2", "1e+", "1.23e3!", "1e400", "0e40000", "-1e-400",
          "+2E-5suffix", "5e-324", "2.2250738585072014e-308", "1.7976931348623157e308", "1_000", " a"),
         b'error\nerror\n-0.0\n""\n1.0\n".e2"\n1.0\n"e+"\n1230.0\n"!"\nerror\n0.0\n""\n-0.0\n""\n'
         b'2.0e-5\n"suffix"\n5.0e-324\n""\n2.2250738585072014e-308\n""\n1.7976931348623157e308\n""\n1.0\n"_000"\nerror\n'),
        (("raw",), b"1.0\n<<0, 255>>\n"),
        (("round", "-1.5", "-0.5", "-0.49999999999999994", "0.49999999999999994", "0.5", "1.5",
          "-9.223372036854776e18", "9.223372036854776e18", "1.7976931348623157e308", "-1.7976931348623157e308"),
         lines([-2, -1, 0, 0, 1, 2, -(2**63), 2**63, largest, -largest])),
        (("max",), b"1.0\n1\n"),
    ]:
        oracle = run([*elixir, *args], root, env)
        assert oracle.stdout == expected and oracle.stderr == b"", (args, oracle)
        if native:
            actual = run([*native, *args], root, env)
            assert actual.stdout == expected and actual.stderr == b"", (args, actual)

    generator = random.Random(37)
    decimals = []
    for _ in range(256):
        digits = "".join(generator.choices("0123456789", k=generator.randrange(1, 110)))
        dot = generator.randrange(0, len(digits) + 1)
        sign = generator.choice(["", "+", "-"])
        exponent = generator.randrange(-370, 350)
        tail = generator.choice(["", "e+", " note", ".next", "_"])
        decimals.append(f"{sign}{digits[:dot]}.{digits[dot:]}e{exponent}{tail}")
    oracle = run([*elixir, "parse", *decimals], root, env)
    assert oracle.stderr == b""
    if native:
        actual = run([*native, "parse", *decimals], root, env)
        assert actual.stdout == oracle.stdout and actual.stderr == b""

    for args, error in [
        (("empty",), b"** (Enum.EmptyError) empty error\n"),
        (("round", "bad"), b"** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: not a tuple\n"),
        (("sparkline", "1 1 1"), b"** (ArithmeticError) bad argument in arithmetic expression\n"),
    ]:
        for command in [elixir, native] if native else [elixir]:
            failed = subprocess.run([*command, *args], cwd=root, env=env, capture_output=True, timeout=30)
            assert failed.returncode == 1 and failed.stdout == b"", (args, failed)
            assert failed.stderr.startswith(error), (args, failed.stderr)


def check_printable(source, paths, root, env):
    elixir = ["elixir", "-r", source, "-e", "NativePrintableSnippet.main()", "--"]
    native = [paths["printable"]["executable"]] if paths else None
    encoded = run([*elixir, "all"], root, env)
    assert encoded.stdout.endswith(b"\ntrue\n") and encoded.stderr == b"", encoded
    if native:
        actual = run([*native, "all"], root, env)
        assert actual.stdout == encoded.stdout and actual.stderr == b"", actual

    escaped = lines([
        '""',
        r'"\a\b\t\n\v\f\r\e\d\"\\\#{"',
        "<<0, 1, 255>>",
        "<<194, 159>>",
        r'"\u00A0\u061C\u200D' + "\u202F" + r'\u2060\uFEFF"',
        "<<239, 191, 190>>",
        "<<" + ", ".join("1" for _ in range(199)) + ">>",
        "<<" + ", ".join("1" for _ in range(200)) + ">>",
        "<<" + "1, " * 200 + "...>>",
        '"' + "é" * 4096 + '"',
        '"' + "é" * 4096 + '" <> ...',
        '"' + "é" * 4096 + '" <> ...',
        '"' + r"\#{" * 2048 + r"\xFF" + "z" * 2047 + '" <> ...',
    ])
    checks = [
        (("inspect",), escaped),
        (("decode", "⇩"), b"\n\n"),
        (("segment", "integer", "1"), b"<<1>>\n"),
        (("segment", "integer", "0"), b'""\n'),
    ]
    for args, expected in checks:
        beam = run([*elixir, *args], root, env)
        assert beam.stdout == expected and beam.stderr == b"", args
        if native:
            actual = run([*native, *args], root, env)
            assert actual.stdout == expected and actual.stderr == b"", args

    errors = [
        (("decode", "☃"), '** (RuntimeError) Character "☃" with codepoint 9731 and length 3 was not in the decode list'),
        (("decode", "\u200D"), r'** (RuntimeError) Character "\u200D" with codepoint 8205 and length 3 was not in the decode list'),
        (("segment", "none", "0"), "** (ArgumentError) construction of binary failed: segment 1 of type 'integer': expected an integer but got: nil"),
        (("segment", "none", "-1"), "** (ArgumentError) construction of binary failed: segment 1 of type 'integer': expected a non-negative integer as size but got: -1"),
    ]
    commands = [elixir, native] if native else [elixir]
    for args, message in errors:
        for command in commands:
            result = subprocess.run([*command, *args], cwd=root, env=env, capture_output=True, timeout=30)
            assert result.returncode == 1 and result.stdout == b"", (args, result)
            assert result.stderr.splitlines()[0] == message.encode(), (args, result.stderr)


def check_recursive_layouts(source, paths, root, env):
    matrices = [
        ((), []),
        (("", ""), []),
        (("1 2 3", "4 5 6"), [[1, 4], [2, 5], [3, 6]]),
        (("", "1 2", "3", "4 5 6"), [[1, 3, 4], [2, 5], [6]]),
        ((f"{2**100} 0", f"{-2**100} 1"), [[2**100, -2**100], [0, 1]]),
    ]
    for rows, columns in matrices:
        expected = b"".join(b"column\n" + lines(column) for column in columns)
        compare(source, paths, root, env, "transpose", rows, expected, module="NativeRecursiveSnippets")

    words = ("ba", "ab", "abc", "foobar", "café", "cfaé")
    edits = [
        ("ab", "^(?>ab|ba|ab.|a.b|.ab|a.?|.?b)$", b"true\ntrue\nfalse\nfalse\nfalse\nfalse\n"),
        ("café", "^(?>café|caéf|cfaé|acfé|café.|caf.é|ca.fé|c.afé|.café|caf.?|ca.?é|c.?fé|.?afé)$",
         b"false\nfalse\nfalse\nfalse\ntrue\ntrue\n"),
        ("abcd", "^(?>abcd|abdc|acbd|bacd|abcd.|abc.d|ab.cd|a.bcd|.abcd|abc.?|ab.?d|a.?cd|.?bcd)$",
         b"false\nfalse\ntrue\nfalse\nfalse\nfalse\n"),
    ]
    for ideal, regex, matched in edits:
        compare(source, paths, root, env, "distance_one", (ideal, *words), lines([regex]) + matched,
                module="NativeRecursiveSnippets")


def check_numbers_to_words(source, paths, root, env):
    cases = [
        (0, "zero"),
        (17, "seventeen"),
        (-42, "negative forty two"),
        (104, "one hundred four"),
        (-908, "negative nine hundred eight"),
        (1001001, "one million one thousand one"),
        (1000000001, "one billion one"),
        (10**24 + 11, "one septillion eleven"),
        (10**33, "one decillion"),
    ]
    argv = tuple(str(value) for value, _ in cases)
    expected = lines(word for _, word in cases)
    compare(source, {"main": paths["numbers_to_words"]} if paths else None, root, env,
            "main", argv, expected, module="NativeNumbersToWords")

    out_of_range = str(10**36)
    message = b"** (ArgumentError) Dude. That number is too long. I don't know how to say it."
    commands = [["elixir", "-r", source, "-e", "NativeNumbersToWords.main()", "--", out_of_range]]
    if paths:
        commands.append([paths["numbers_to_words"]["executable"], out_of_range])
    for command in commands:
        result = subprocess.run(command, cwd=root, env=env, capture_output=True, timeout=30)
        assert result.returncode == 1 and result.stdout == b"", result
        assert result.stderr.splitlines()[0] == message, result.stderr

    for size in (0, 1, 2, 5, 128):
        matches_two = "true" if size == 2 else "false"
        output = lines(["true", 1 if size == 0 else 2, "true", "true", matches_two,
                        matches_two, "false", size + 2, matches_two])
        compare(source, paths, root, env, "recursive_lists", (str(size),), output,
                module="NativeNumbersToWords")


def check_additional_samples(source, paths, root, env):
    module = "NativeAdditionalSamples"

    for text, ending, strip, expected in [
        ("Peter was here", "here", "e", ["true", "Peter was ", "Peter was her"]),
        ("Peter was here", "was", "re", ["false", "Peter was here", "Peter was he"]),
        ("αββ", "β", "β", ["true", "αβ", "α"]),
        ("🐈 café  ", "  ", " ", ["true", "🐈 café", "🐈 café"]),
        ("", "", " ", ["false", "", ""]),
        ("tail", "", " ", ["false", "tail", "tail"]),
        ("same", "same", "same", ["true", "", ""]),
    ]:
        compare(source, paths, root, env, "tails", (text, ending, strip), lines(expected), module=module)

    for argv, expected in [
        ((), "none"),
        (("one",), "first"),
        (("two",), "second"),
        (("other",), "later"),
    ]:
        compare(source, paths, root, env, "cookie", argv, lines([expected]), module=module)

    def halton_fraction(index, base):
        numerator, denominator = 0, 1
        while index:
            index, digit = divmod(index, base)
            numerator = numerator * base + digit
            denominator *= base
        return f"{numerator}/{denominator}"

    for base, count in [(2, 0), (2, 17), (3, 82), (4, 129), (7, 257), (2**74, 5)]:
        expected = lines(halton_fraction(index, base) for index in range(1, count + 1))
        compare(source, paths, root, env, "halton", (str(base), str(count)), expected, module=module)


def check_deep_values(source, paths, root, env):
    programs = {"main": paths["deep_values"], "effects": paths["flat_map_effects"]} if paths else None
    for text, expected in [
        ("found", ["true", "false", "false"]),
        ("unused", ["false", "true", "false"]),
        ("missing", ["false", "false", "true"]),
    ]:
        compare(source, programs, root, env, "main", (text,), lines(expected), module="NativeDeepValues")

    compare(source, programs, root, env, "effects", (),
            lines(["empty", "nested", "values", "true", "true"]), module="NativeDeepValues")


def check_side_by_side(source, paths, root, env):
    programs = {"main": paths["side_by_side"]} if paths else None
    for args, passes in [
        ((), "true"),
        (("x", "x", "y", "y", "x", "x"), "true"),
        (("x", "y", "x", "y"), "false"),
        (("", "", "é", "é", ""), "true"),
        (("é", "é", "é", "é"), "false"),
    ]:
        expected = lines(["true", "false", "true", "true", passes, "true"])
        compare(source, programs, root, env, "main", args, expected, module="NativeSideBySide")


def check_myers_apply(source, paths, root, env):
    programs = {"main": paths["myers_apply"]} if paths else None
    for args, expected in [
        (("skip",), "nothing"),
        (("roundtrip", "this is a test", "this is Test!"),
         '[s: 8, d: 3, i: "T", s: 3, i: "!"]\nthis is Test!'),
        (("roundtrip", "a é!", "a λ!"),
         '[s: 2, d: 1, i: "λ", s: 1]\na λ!'),
        (("insert",), "nothingman"),
        (("ascii",), "this is Test!"),
        (("utf8", "café"), "café🙂λ"),
        (("utf8", ""), "🙂λ"),
        (("empty",), ""),
        (("short-input",), "match error"),
        (("short-script",), "function clause error"),
    ]:
        compare(source, programs, root, env, "main", args, lines([expected]), module="NativeMyersApply")

    words = ["".join(chars) for length in range(5) for chars in product("ab", repeat=length)]
    words += ["🇺🇸🇨🇦", "🇺🇸", "🇨", "é", "café🍊", "\r\n", "🍊🍊"]
    pairs = list(product(words, repeat=2))
    args = list(chain.from_iterable(pairs))
    oracle = run(["elixir", "-r", source, "-e", "NativeStringMyers.main()", "--", *args], root, env)
    assert len(oracle.stdout.splitlines()) == len(pairs) + 1 and oracle.stderr == b"", oracle
    if paths:
        native = run([paths["string_myers"]["executable"], *args], root, env)
        assert native.stderr == b"", native
        samples = [*pairs, "malformed UTF-8"]
        for index, (expected, actual) in enumerate(zip(oracle.stdout.splitlines(), native.stdout.splitlines(), strict=True)):
            assert actual == expected, (samples[index], actual, expected)


def check_do_block(source, paths, root, env):
    programs = {"main": paths["do_block"]} if paths else None
    compare(source, programs, root, env, "main", (), lines(["Now", '"what is the meaning"']),
            module="OriginalDoWhat")
    programs = {"main": paths["keyword_lookup"]} if paths else None
    for option, matched, name in [
        ("binary", '"binary"', '"binary"'),
        ("mixed", "30", '"written"'),
        ("empty", ":fallback", "nil"),
    ]:
        expected = lines(["list", "key", "default", matched, "true", name,
                          '%{"' + option + '" => :single}', "entry", '"once"', ":こんにちは世界"])
        compare(source, programs, root, env, "main", (option,), expected, module="NativeKeywordLookup")


def check_upto100(source, paths, root, env):
    expressions = []
    for operators in product(("", "+", "-"), repeat=8):
        expression = "1" + "".join(op + str(number) for number, op in enumerate(operators, 2))
        if sum(map(int, re.findall(r"[+-]?\d+", expression))) == 100:
            expressions.append(expression)
    assert len(expressions) == 11
    programs = {"go": paths["upto100"]} if paths else None
    compare(source, programs, root, env, "go", (), lines(expressions), module="Upto100")


def check_streaming_fizzbuzz(source, paths, root, env):
    def label(value):
        return "fizzbuzz" if value % 15 == 0 else "fizz" if value % 3 == 0 else "buzz" if value % 5 == 0 else str(value)

    programs = {"main": paths["streaming_fizzbuzz"]} if paths else None
    for start, count in [(0, 0), (0, 10), (0, 15), (20, 10), (-17, 17)]:
        tuples = "[" + ", ".join(f'{{{value}, "{label(value)}"}}' for value in range(start + 1, start + count + 1)) + "]"
        binary_labels = "[" + ", ".join(json.dumps(label(value)) for value in range(1, count + 1)) + "]"
        compare(source, programs, root, env, "main", (str(start), str(count)), lines([tuples, binary_labels]),
                module="OriginalStreamingFizzBuzz")


def check_xml(source, paths, root, env):
    depth = 64
    count = 32
    children = "".join(f"<b>{index}</b>" for index in range(count))
    reversed_children = ", ".join(f'%{{"b" => "{index}"}}' for index in reversed(range(count)))

    cases = [
        ("<root>value</root>", '%{"root" => "value"}'),
        ("<a></a>", '%{"a" => ""}'),
        ("<a><b>c</b></a>", '%{"a" => %{"b" => "c"}}'),
        ("<a><b>foo</b><b>bar</b></a>", '%{"a" => [%{"b" => "bar"}, %{"b" => "foo"}]}'),
        ('<a href="http">b</a>', '%{"a" => %{attribs: %{"href" => "http"}, vals: "b"}}'),
        ('<a href="http"><b id="1">foo</b><b>bar</b>text</a>',
         '%{"a" => %{attribs: %{"href" => "http"}, vals: [%{"b" => %{attribs: %{}, vals: ["bar"]}}, '
         '%{"b" => %{attribs: %{"id" => "1"}, vals: ["foo"]}}]}}'),
        ('<a title="é" b="🍊"><x>漢字</x></a>',
         '%{"a" => %{attribs: %{"b" => "🍊", "title" => "é"}, '
         'vals: [%{"x" => %{attribs: %{}, vals: ["漢字"]}}]}}'),
        ("<root>value</rot>", "match error"),
        ("<a><b>nested</b></a>trailing", "match error"),
        ("", "clause error"),
        ("<a>" * depth + "node" + "</a>" * depth, '%{"a" => ' * depth + '"node"' + "}" * depth),
        ("<a>" + children + "</a>", '%{"a" => [' + reversed_children + "]}"),
    ]
    programs = {"main": paths["xml_parser"]} if paths else None
    for xml, expected in cases:
        compare(source, programs, root, env, "main", (xml,), lines([expected]), module="NativeXmlInspect")

    programs = {"raw_bytes": paths["iodata"]} if paths else None
    for text in ("", "café🍊"):
        compare(source, programs, root, env, "raw_bytes", (text,), b"true\n" * 3, module="NativeXmlChecks")

    input_xml = "<a><b>nested</b></a>trailing"
    error = b'** (MatchError) no match of right hand side value:\n\n    {%{"a" => %{"b" => "nested"}}, "trailing"}\n\n'
    oracle = subprocess.run(["elixir", "-r", source, "-e", "NativeXmlChecks.uncaught()", "--", input_xml],
                            cwd=root, env=env, capture_output=True, timeout=30)
    assert oracle.returncode == 1 and oracle.stdout == b"" and oracle.stderr.startswith(error), oracle
    if paths:
        native = subprocess.run([paths["xml_error"]["executable"], input_xml], cwd=root, env=env,
                                capture_output=True, timeout=30)
        assert native.returncode == 1 and native.stdout == b"" and native.stderr == error, native
        report = json.loads((Path(paths["xml_parser"]["evidence"]) / "reachability.json").read_text())
        assert "recursive-map-return" in report["capabilities"]
        assert "IO.iodata_to_binary/1" in report["adapters"]
        assert {"Xml.parse/1", "Xml.element/2", "Xml.contents/5"} <= report["functions"].keys()
        raw = json.loads((Path(paths["iodata"]["evidence"]) / "reachability.json").read_text())
        assert raw["dependencies"] == [] and "recursive-map-return" not in raw["capabilities"], raw
        rejected = subprocess.run(["exn", "check", source, "--native", "--entry", "NativeXmlChecks.etf/0"],
                                  cwd=root, env=env, capture_output=True, timeout=30)
        assert rejected.returncode == 1 and b"ETF worker handler must return a typed ETF term" in rejected.stderr, rejected


def check_mandelbrot(source, paths, root, env):
    def pixel(re, im):
        zr, zi, squared = re, im, re * re + im * im
        count = 0
        while count < 30 and squared <= 4.0:
            a, b = zr * zr, zi * zi
            zr, zi, squared = a - b + re, 2 * zr * zi + im, a + b
            count += 1
        return chr(62 - (count if count == 30 else count - 1))

    rows = [
        "".join(pixel(-2.0 + (3.0 / 59) * x, -1.0 + (2.0 / 21) * y) for x in range(60))
        for y in range(22)
    ]
    programs = {"set": paths["mandelbrot"]} if paths else None
    compare(source, programs, root, env, "set", (), lines(rows), module="Mandelbrot")


def check_parallel_map(source, paths, root, env):
    programs = {"main": paths["parallel"]} if paths else None
    for count in (1, 50, 256):
        compare(source, programs, root, {**env, "TOKIO_WORKER_THREADS": "2"}, "main", (str(count),),
                lines(item * item for item in range(1, count + 1)), module="NativeParallelMap")


def check_streaming_pi(source, paths, root, env):
    digits = "3141592653589793238462643383279502884197169399375105"
    for count in (0, 6, len(digits)):
        arguments = [str(count)]
        oracle = run(["elixir", "-r", source, "-e", "NativeStreamingPi.main()", "--", *arguments], root, env)
        final = "[" + ", ".join(digits[:count]) + "]"
        assert oracle.stdout.splitlines()[-1] == final.encode() and oracle.stderr == b"", oracle
        if paths:
            native = run([paths["streaming_pi"]["executable"], *arguments], root, env)
            assert native.stdout == oracle.stdout and native.stderr == b"", native

    command = ["elixir", "-r", source, "-e", "NativeStreamingPiCli.main()", "--"]
    for count in (1, 6, len(digits)):
        arguments = [str(count)]
        oracle = run([*command, *arguments], root, env)
        assert oracle.stdout.splitlines()[-1] == f"{digits[0]}.{digits[1:count]}".encode(), oracle
        assert oracle.stderr == f"Computing first {count} digits of Pi...\n".encode(), oracle
        if paths:
            native = run([paths["streaming_pi_cli"]["executable"], *arguments], root, env)
            assert native.stdout == oracle.stdout and native.stderr == oracle.stderr, native

    error = b"** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a binary\n"
    oracle = subprocess.run(command, cwd=root, env=env, capture_output=True, timeout=30)
    assert oracle.returncode == 1 and oracle.stdout == b"" and oracle.stderr.startswith(error), oracle
    if paths:
        native = subprocess.run([paths["streaming_pi_cli"]["executable"]], cwd=root, env=env,
                                capture_output=True, timeout=30)
        assert native.returncode == 1 and native.stdout == b"" and native.stderr == error, native


def check_for_syntax(source, paths, root, env):
    programs = {"main": paths["for_syntax"]} if paths else None
    expected = [
        "[2, 4, 6, 8]", "[2, 3, 4, 6]", "[2, 4, 6]", '["JOHN", "MEG"]',
        "[{213, 45, 132}, {64, 76, 32}, {76, 0, 0}, {234, 32, 15}]", '"helloworld"',
        "[",
        '  {2, "Table", "21b2de86-7c75-11e7-8acc-00218628f526", 4, 105.0, nil},',
        '  {3, "Chair", "21b2de86-7c75-11e7-8acc-00218628f526", 4, 35.0, nil},',
        '  {8, "Buffet", "21b2de86-7c75-11e7-8acc-00218628f526", 4, 210.0, nil}',
        "]",
    ]
    compare(source, programs, root, env, "main", (), lines(expected), module="NativeForSyntax")


def check_gambling(source, paths, root, env):
    cases = {
        "ruin": ["Ran out of money with 3 games left to play.", "Win odds: 0.0%", "Bet per game: $1"],
        "survive": ["We didn't go bankrupt!", "Win odds: 100.0%", "Bet per game: $1", "Cash left: $7"],
        "original": ["We didn't go bankrupt!", "Win odds: 49.0%", "Bet per game: $1", "Cash left: $44"],
    }
    programs = {"main": paths["gambling"]} if paths else None
    for mode, expected in cases.items():
        compare(source, programs, root, env, "main", (mode,), lines(expected), module="NativeGambling")

    for algorithm in ("exs64", "exsss", "unseeded"):
        oracle = run(["elixir", "-r", source, "-e", "NativeRandomDraws.main()", "--", algorithm], root, env)
        assert oracle.stderr == b"", oracle
        if algorithm == "unseeded":
            assert oracle.stdout == b"true\n" * 100, oracle
        else:
            values = oracle.stdout.splitlines()
            assert len(values) == 17 and sorted(values[8].split(b",")) == [b"1", b"2", b"3", b"4", b"5"]
            assert all(0 <= int(bits) < 0x3ff0000000000000 for bits in values[:8] + values[9:]), values
        if paths:
            native = run([paths["random_draws"]["executable"], algorithm], root, env)
            assert native.stdout == oracle.stdout and native.stderr == b"", native


def check_sparkline_idea(source, paths, root, env):
    args = ("1 2.5 3 5, 3 1", "1 2 3, 5 2 1", "10 20 30")
    expected = lines(["true", "true", "▁▄▅█▅▁", "▁▃▅█▃▁", "▁▅█"])
    programs = {"main": paths["sparkline_idea"]} if paths else None
    compare(source, programs, root, env, "main", args, expected, module="NativeSparklineIdea")

    programs = {"main": paths["map_field"]} if paths else None
    expected = lines(["evaluated fallback", "true", "true", "evaluated fallback", "true",
                      "evaluated fallback", "true"])
    compare(source, programs, root, env, "main", (), expected, module="NativeMapFieldProof")


def check_closure_pin(source, paths, root, env):
    programs = {"main": paths["closure_pin"]} if paths else None
    compare(source, programs, root, env, "main", (), b"18\n19\n", module="NativeClosurePin")


if __name__ == "__main__":
    source = Path(sys.argv[1]).resolve()
    paths = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    with tempfile.TemporaryDirectory(prefix="exnative-snippets-") as scratch:
        root = Path(scratch)
        env = {"PATH": os.environ["PATH"], "HOME": scratch, "LANG": "C.UTF-8", "ERL_FLAGS": "+S 2:2"}
        check(source, paths, root, env)
        check_maze(source.with_name("maze.ex"), paths, root, env)
        check_additional(source.with_name("additional.ex"), paths, root, env)
        check_additional_samples(source.with_name("more-samples.ex"), paths, root, env)
        check_deep_values(source.with_name("find-deep-values.ex"), paths, root, env)
        check_side_by_side(source.with_name("side-by-side.ex"), paths, root, env)
        check_myers_apply(source.with_name("myers-diff-apply.ex"), paths, root, env)
        check_do_block(source.with_name("do-block.ex"), paths, root, env)
        check_upto100(source.with_name("upto100.ex"), paths, root, env)
        check_streaming_fizzbuzz(source.with_name("streaming-fizzbuzz.ex"), paths, root, env)
        check_xml(source.with_name("xml-parser.ex"), paths, root, env)
        check_mandelbrot(source.with_name("mandelbrot.ex"), paths, root, env)
        check_parallel_map(source.with_name("parallel.ex"), paths, root, env)
        check_streaming_pi(source.with_name("streaming-pi.ex"), paths, root, env)
        check_recursive_layouts(source.with_name("recursive_layouts.ex"), paths, root, env)
        check_numbers_to_words(source.with_name("numbers-to-words.ex"), paths, root, env)
        check_printable(source.with_name("printable.ex"), paths, root, env)
        check_sparkline(source.with_name("sparkline.ex"), paths, root, env)
        check_sparkline_idea(source.with_name("sparkline-idea.ex"), paths, root, env)
        check_closure_pin(source.with_name("closure-pin.ex"), paths, root, env)
        check_stream_iterate(source.with_name("stream.ex"), paths, root, env)
        check_stream_unfold(source.with_name("stream.ex"), paths, root, env)
        check_resource_stream(source.with_name("resource.ex"), paths, root, env)
        check_functional_fizzbuzz(source.with_name("functional-fizzbuzz.ex"), paths, root, env)
        check_rle(source.with_name("rle.ex"), paths, root, env)
        check_regex_exercise(source.with_name("regex-exercise.ex"), paths, root, env)
        check_random(source.with_name("random.ex"), paths, root, env)
        check_gambling(source.with_name("gambling.ex"), paths, root, env)
        check_for_syntax(source.with_name("for-syntax.ex"), paths, root, env)
        check_maze_generation(source.with_name("maze-generation.ex"), paths, root, env)
    print("Original Elixir snippets matched the native executables" if paths else "Elixir snippet outputs verified")
