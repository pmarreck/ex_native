---
description: "Test an existing raw-byte filename on a disposable filesystem before attributing a read error to character conversion."
datetime: 2026-12-03T06:54:00-05:00
tags: [memory, exnative, filesystem, unicode, testing]
---

A filesystem can reject a raw-byte pathname before a language runtime's
filename conversion becomes relevant. On Unix, pinned OTP accepts binary
pathnames with invalid UTF-8 when the filesystem accepts those bytes. Its
result for a missing raw name can differ across filesystems.

Create one actual raw-byte filename in a disposable directory and run both
the reference and native program in that directory. Check the returned
contents and stderr. Compare Windows separately because its filename decoder
falls back to Latin-1 for invalid UTF-8 and applies its own separator rules.
