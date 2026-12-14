---
description: "A shell helper that test scripts source must not keep state in a generic global such as expected, because a script's own assignment replaces it silently."
datetime: 2026-12-14T14:39:28-05:00 # EST
tags: [memory, bash, shell, tests, cli-helpers, globals, variables, check-scripts]
---
tests/cli-helpers.sh set `expected=$work/expected` and `expect_bytes` wrote the
expected output to the file it named. The M3 check later stored a report in
`expected` at its top level. Every later `expect_bytes` then wrote to a "path" made
of the report's text, and with a slash in the text the check failed with
"could not write expected output". Two older checks did the same with text that
held no slash. Each run then made a file of that odd name in the check's directory
and compared against it, so nothing failed and nobody noticed.

A sourced helper's globals share one namespace with every script that sources
it. Give the helper's state specific names, here `expected_output_file`, and
declare a function's own variables `local`.
