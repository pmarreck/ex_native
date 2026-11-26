#!/bin/sh
set -eu

tool=${0##*/}
case "$tool" in
    cargo|rustc|rustdoc) parent=.. ;;
    rust-lld|rust-objcopy|wasm-component-ld) parent=../../../.. ;;
    ld.lld|wasm-ld|lld-link|ld64.lld) parent=../../../../.. ;;
    *) printf 'Unexpected Rust tool name: %s\n' "$tool" >&2; exit 2 ;;
esac

directory=$(CDPATH='' cd -- "${0%/*}" && pwd -P)
root=$(CDPATH='' cd -- "$directory/$parent" && pwd -P)
if [ "$tool" = rustc ] || [ "$tool" = rustdoc ]; then
    found=
    explicit_target=
    explicit_linker=
    for argument in "$@"; do
        case "$argument" in
            --sysroot|--sysroot=*) found=1 ;;
            --target|--target=*) explicit_target=1 ;;
            -Clinker=*|linker=*) explicit_linker=1 ;;
        esac
    done
    if [ -z "$found" ]; then set -- "--sysroot=$root" "$@"; fi
    # Cargo gives target flags to target code only. Unqualified rustc calls
    # compile host build scripts using this toolchain's musl standard library.
    if [ "$tool" = rustc ] && [ -z "$explicit_target" ] && [ -z "$explicit_linker" ]; then
        set -- -Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes "$@"
    fi
fi

exec "$root/lib/libc.so" --library-path "$root/lib" --argv0 "$directory/$tool" \
    "$directory/$tool.upstream" "$@"
