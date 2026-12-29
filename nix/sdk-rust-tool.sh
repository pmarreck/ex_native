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
    proc_macro=
    previous=
    for argument in "$@"; do
        case "$argument" in
            --sysroot|--sysroot=*) found=1 ;;
            --target|--target=*) explicit_target=1 ;;
            -Clinker=*|linker=*) explicit_linker=1 ;;
            --crate-type=proc-macro) proc_macro=1 ;;
            proc-macro) if [ "$previous" = --crate-type ]; then proc_macro=1; fi ;;
        esac
        previous=$argument
    done
    if [ -z "$found" ]; then set -- "--sysroot=$root" "$@"; fi
    # Cargo gives target flags to target code only. Unqualified rustc calls
    # compile host build scripts using this toolchain's musl standard library.
    if [ "$tool" = rustc ] && [ -z "$explicit_target" ] && [ -z "$explicit_linker" ]; then
        set -- -Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes "$@"
        # Procedural macros are shared objects loaded into rustc itself.
        # Resolve libc and the unwinder from the rustc runtime before the
        # self-contained application's static libc.a.
        if [ -n "$proc_macro" ]; then set -- "-Lnative=$root/lib" "$@"; fi
    fi
fi

exec "$root/lib/libc.so" --library-path "$root/lib" --argv0 "$directory/$tool" \
    "$directory/$tool.upstream" "$@"
