#!/bin/sh
set -eu

bin=$(CDPATH='' cd -- "${0%/*}" && pwd -P)
root=$(CDPATH='' cd -- "$bin/.." && pwd -P)
abi="$root/lib/rustlib/x86_64-unknown-linux-gnu/link-abi"
lld="$root/lib/rustlib/x86_64-unknown-linux-musl/bin/rust-lld"

# rustc invokes an ld.lld-flavor path with this selector. Keep it first
# when inserting arguments for the bundled multi-target rust-lld binary.
if [ "${1-}" != -flavor ] || [ "${2-}" != gnu ]; then
    printf "%s\n" "Expected rustc -Clinker-flavor=ld.lld GNU invocation" >&2
    exit 2
fi
shift 2

# Rust supplies objects, libraries, and the PIE flag. Supply the Linux GNU
# startup objects and loader that a compiler driver would normally add.
exec "$lld" -flavor gnu --sysroot="$abi" -m elf_x86_64 \
    --dynamic-linker /lib64/ld-linux-x86-64.so.2 "-L$abi" \
    "$abi/Scrt1.o" "$abi/crti.o" "$abi/crtbeginS.o" \
    "$@" "$abi/crtendS.o" "$abi/crtn.o"
