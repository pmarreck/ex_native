# What correctly rounded math costs in binary size

Measured on 2026-12-08, with core_math_rs at 24e8949, for static Linux
amd64 programs built as the Nix application builder builds them
(opt-level `s`, fat link-time optimization, one codegen unit, stripped).
Each program parses one float from its arguments and prints the bits of
`:math.floor/1` and the functions it calls. Growth is measured against the
same program calling only `floor` (695,392 bytes), which is byte-identical
before and after the switch. Decision 0014 explains the choice; the math
check (`tests/m2/math/check.sh`, `tests/m2/math/size.ex`) holds the port to
budgets.

## Against the libm crate

| programs calling | libm (before) | core_math_rs | ratio |
| --- | --- | --- | --- |
| `exp` | +704 bytes | +7,872 bytes | 11x |
| all twenty | +21,536 bytes | +302,656 bytes | 14x |

The libm crate computes each function with one polynomial and a few
constants, accurate to an ulp or two. CORE-MATH reaches the correctly
rounded result with a fast path and an accurate path that use precomputed
tables, so most of the growth is read-only data:

| all twenty | read-only data | code |
| --- | --- | --- |
| libm | +4,928 bytes | +15,328 bytes |
| core_math_rs | +187,200 bytes | +108,288 bytes |

## By function

Growth of a program calling `floor` and one function, in bytes; xz is the
growth of the whole binary compressed with `xz -9e`.

| function | raw | tables | code | xz |
| --- | --- | --- | --- | --- |
| pow | 77,056 | 54,720 | 21,072 | 28,356 |
| erfc | 45,088 | 28,256 | 16,096 | 31,420 |
| tan | 35,776 | 25,600 | 9,312 | 20,784 |
| erf | 32,064 | 24,640 | 6,848 | 26,096 |
| log | 29,376 | 24,768 | 4,064 | 14,460 |
| log10 | 29,376 | 24,736 | 4,096 | 14,024 |
| sin | 17,248 | 11,296 | 5,136 | 10,936 |
| cos | 16,992 | 11,328 | 4,864 | 10,880 |
| atan2 | 13,632 | 4,608 | 8,288 | 7,516 |
| asinh | 12,384 | 5,344 | 6,432 | 7,068 |
| acosh | 12,000 | 4,768 | 6,608 | 6,432 |
| atanh | 12,000 | 4,640 | 6,880 | 6,492 |
| sinh | 9,856 | 3,712 | 5,616 | 5,944 |
| tanh | 9,504 | 3,008 | 6,096 | 5,596 |
| asin | 8,832 | 3,744 | 4,464 | 5,408 |
| cosh | 8,832 | 2,944 | 5,360 | 5,276 |
| acos | 8,416 | 3,168 | 4,688 | 5,464 |
| log2 | 7,872 | 4,096 | 3,312 | 4,844 |
| exp | 7,840 | 2,784 | 4,384 | 4,992 |
| atan | 7,808 | 3,168 | 4,144 | 4,936 |

Functions of one family share tables: `log` and `log10` together add
41,184 bytes, not 58,752; `sin` and `cos` 21,792, not 34,240; `erf` and
`erfc` 55,552, not 77,152. All twenty add 302,656, against 395,000 for
the sum of the rows.

## Compression

The tables compress about 2 to 1 (the 187,200 bytes of all twenty to
96,772 with xz), the code about 2.6 to 1, and the error functions' tables
hardly at all: they are binary64 constants, close to random bits. A
compressed release archive recovers about half of the growth. Compressing
the tables inside the binary would cost every program a decompression at
startup and the memory to hold the result, so programs keep them as they
are.

## Build time

The port adds 0.2 to 0.6 seconds to a program's build: under link-time
optimization Cargo compiles it only to LLVM bitcode, and machine code is
generated only for the functions the program reaches. `exp`'s main path,
built within an opt-level `s` program, is the same machine code as in a
whole-program opt-level 3 build, and its accurate path differs by two
instructions.

## Method

The compiler of the routing change emitted each program (`emit-rust
--native`), and Cargo built it with `--frozen --release` for
`x86_64-unknown-linux-musl`, with the static linker flags of
`nix/application.nix` and the crates of the math fixture's vendor
directory. `size -A` gave the sections, `nm` on unstripped builds the
port's symbols (none for `floor` alone, 2 for `exp`, 53 for all twenty),
and the libm figures came from the compiler of the commit before the
switch.
