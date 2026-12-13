---
description: "When a check derives the set of error reasons by scanning source for error calls, require every call to spell its reason as a literal and fail on any that does not, or a helper or variable silently hides reasons from coverage."
datetime: 2026-12-13T10:58:43-05:00 # EST
tags: [testing, coverage, mechanical-check, source-scan, errors, completeness, expander]
---
ExNative's expander comparison scans `crates/exnative-expander/src` for
`file_error(`, `function_error(` and `module_error(` and takes the first
word of each call's first string literal as a reason that needs a
rejection case. Its first run missed four reasons: one helper closure
took the reason as a parameter (`undefined("undefined_var", ...)`), and
one call built it from a variable (`format!("{key} {kind}")`). The scan
saw neither as reasons, so their missing cases went unreported.

The fix was two-sided. Every call now writes its reason literally,
branching at the call site where two reasons share code. The scan
reports any call outside the defining module whose arguments hold no
literal, so a future helper fails the check instead of hiding. The scan
walks each call to its matching parenthesis, skipping string contents,
so a nested call before the literal (`file_error(&nowhere(), "x")`) still
counts. Its unit test covers both the found and the unspelled forms.
