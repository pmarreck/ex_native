#!/usr/bin/env bash
set -euo pipefail

application=${1:?PE executable}
evidence=${2:?PE evidence directory}
arch=${3:?PE architecture}

case $arch in
    amd64) machine='IMAGE_FILE_MACHINE_AMD64 (0x8664)' ;;
    arm64) machine='IMAGE_FILE_MACHINE_ARM64 (0xAA64)' ;;
    *) printf 'Unexpected PE architecture: %s\n' "$arch" >&2; exit 1 ;;
esac

llvm-readobj --file-headers --coff-imports "$application" > "$evidence/pe-headers.txt"
grep -Fx '  Magic: MZ' "$evidence/pe-headers.txt"
grep -Fx "  Machine: $machine" "$evidence/pe-headers.txt"
grep -Fx '  Magic: 0x20B' "$evidence/pe-headers.txt"
grep -Fx '  Subsystem: IMAGE_SUBSYSTEM_WINDOWS_CUI (0x3)' "$evidence/pe-headers.txt"
awk '/^Import [{]$|^DelayImport [{]$/ { import = 1 } import && /^  Name: / { print tolower($2) } /^}$/ { import = 0 }' \
    "$evidence/pe-headers.txt" | sort -u > "$evidence/windows-libraries.txt"
grep -Fx kernel32.dll "$evidence/windows-libraries.txt"
cat "$evidence/windows-libraries.txt"
while IFS= read -r library; do
    case $library in
        api-ms-win-core-synch-l1-2-0.dll|advapi32.dll|bcrypt.dll|bcryptprimitives.dll|kernel32.dll|msvcrt.dll|ntdll.dll|ucrtbase.dll|userenv.dll|ws2_32.dll) ;;
        api-ms-win-crt-environment-l1-1-0.dll|api-ms-win-crt-heap-l1-1-0.dll|api-ms-win-crt-locale-l1-1-0.dll|api-ms-win-crt-math-l1-1-0.dll|\
        api-ms-win-crt-private-l1-1-0.dll|api-ms-win-crt-runtime-l1-1-0.dll|api-ms-win-crt-stdio-l1-1-0.dll|api-ms-win-crt-string-l1-1-0.dll) [[ $arch == arm64 ]] ;;
        *) printf 'Unexpected PE import: %s\n' "$library" >&2; exit 1 ;;
    esac
done < "$evidence/windows-libraries.txt"
if LC_ALL=C grep -aqF -- /nix/store/ "$application"; then
    printf '%s\n' 'The generated PE embeds a Nix store path.' >&2
    exit 1
fi
