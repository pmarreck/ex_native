#!/usr/bin/env bash
# Inputs are declared by portable-macos-otp.nix.
# shellcheck disable=SC2154
set -euo pipefail
shopt -s nullglob

otp="$erlang/lib/erlang"
dest="$out/erlang"
runtime="$dest/runtime"
erts=("$otp"/erts-*)
(( ${#erts[@]} == 1 ))
erts_name=${erts[0]##*/}
mkdir -p "$dest/bin" "$dest/lib" "$dest/$erts_name/bin" "$runtime" "$out/elixir/bin"
cp -pR "$otp/releases" "$dest/releases"
cp -L "$otp/bin/start.boot" "$dest/bin/start.boot"

for app in "$otp"/lib/*; do
    app_dir="$dest/lib/${app##*/}"
    mkdir -p "$app_dir"
    for tree in ebin include priv; do
        if [[ -d $app/$tree ]]; then
            cp -pR "$app/$tree" "$app_dir/"
        fi
    done
done

for helper in beam.smp erlexec erl_child_setup inet_gethost epmd heart; do
    install -m755 "${erts[0]}/bin/$helper" "$dest/$erts_name/bin/$helper"
done
install -m755 "$libutil/lib/libutil.dylib" "$runtime/libutil.dylib"
install -m755 "$ncurses/lib/libncursesw.6.dylib" "$runtime/libncursesw.6.dylib"
install -m755 "$zlib/lib/libz.dylib" "$runtime/libz.dylib"
install -m755 "$openssl/lib/libcrypto.3.dylib" "$runtime/libcrypto.3.dylib"
cp -pR "$openssl/lib/ossl-modules" "$runtime/"
chmod -R u+w "$dest"

disk_source=("$otp"/lib/os_mon-*/src/disksup.erl)
(( ${#disk_source[@]} == 1 ))
disk_app=${disk_source[0]%/src/disksup.erl}
sed -E 's@"/nix/store/[^"]+/bin/(bash|sh) -s disksup@"/bin/sh -s disksup@' \
    "${disk_source[0]}" > disksup.erl
ERL_FLAGS='+S 2:2' "$erlang/bin/erlc" +deterministic -o "$dest/lib/${disk_app##*/}/ebin" disksup.erl

# ncurses embeds its default C-string search directory outside the load commands.
# Preserve file offsets and terminate the shorter system directory with zero bytes.
original_terminfo="$ncurses/share/terminfo"
system_terminfo=/usr/share/terminfo
termfile="$runtime/libncursesw.6.dylib"
grep -aobF -- "$original_terminfo" "$termfile" > terminfo-offsets
while IFS=: read -r offset old; do
    [[ $old == "$original_terminfo" ]]
    { printf '%s' "$system_terminfo"; head -c "$(( ${#original_terminfo} - ${#system_terminfo} ))" /dev/zero; } |
        dd status=none of="$termfile" bs=1 seek="$offset" conv=notrunc
done < terminfo-offsets

find "$dest" -type f -print0 > portable-macos-otp-paths
while IFS= read -r -d '' file; do
    IFS= read -rN 2 first < "$file" || true
    if [[ $first == '#!' ]] && grep -aq '/nix/store/' "$file"; then
        sed -Ei '1s@^#! */nix/store/[^ ]+/bin/(sh|bash).*$@#!/bin/sh@' "$file"
    fi
    format=$(file -b -- "$file")
    [[ $format == *Mach-O* ]] || continue
    [[ $format == *arm64* ]]
    own_id=$(otool -D "$file" | sed -n '2p')
    changes=()
    if [[ -n $own_id ]]; then
        changes+=(-id "@loader_path/${file##*/}")
    fi
    otool -L "$file" | awk 'NR > 1 {print $1}' > dylibs
    while IFS= read -r old; do
        [[ $old == "$own_id" ]] && continue
        case "$old" in
            "$sourceOpenssl"/lib/libcrypto.3.dylib|/usr/lib/libcrypto.3.dylib)
                name=libcrypto.3.dylib ;;
            "$ncurses"/lib/libncursesw.6.dylib) name=libncursesw.6.dylib ;;
            "$libutil"/lib/libutil.dylib) name=libutil.dylib ;;
            "$zlib"/lib/libz.dylib) name=libz.dylib ;;
            /usr/lib/*|/System/Library/*) continue ;;
            *) printf 'Unsupported Mach-O dependency %s in %s\n' "$old" "$file" >&2; exit 1 ;;
        esac
        relative=$(realpath --relative-to="${file%/*}" "$runtime/$name")
        changes+=(-change "$old" "@loader_path/$relative")
    done < dylibs
    otool -l "$file" | awk '/cmd LC_RPATH/{show=1} show && /path /{print $2; show=0}' > rpaths
    while IFS= read -r old; do
        case "$old" in
            /nix/store/*) changes+=(-delete_rpath "$old") ;;
            *) printf 'Unsupported Mach-O runpath %s in %s\n' "$old" "$file" >&2; exit 1 ;;
        esac
    done < rpaths
    if (( ${#changes[@]} > 0 )); then
        install_name_tool "${changes[@]}" "$file"
        /usr/bin/codesign --force --sign - "$file"
    fi
    /usr/bin/codesign --verify --strict "$file"
done < portable-macos-otp-paths

cat >"$dest/bin/erl" <<WRAPPER
#!/bin/sh
set -eu
ROOTDIR=\$(CDPATH='' cd "\${0%/*}/.." && pwd -P)
BINDIR=\$ROOTDIR/$erts_name/bin
EMU=beam
PROGNAME=erl
OPENSSL_MODULES=\${OPENSSL_MODULES:-\$ROOTDIR/runtime/ossl-modules}
export ROOTDIR BINDIR EMU PROGNAME OPENSSL_MODULES
exec "\$BINDIR/erlexec" "\$@"
WRAPPER
chmod 755 "$dest/bin/erl"

mkdir -p "$out/elixir/lib"
for app in "$elixir"/lib/elixir/lib/*; do
    mkdir -p "$out/elixir/lib/${app##*/}"
    cp -pR "$app/ebin" "$out/elixir/lib/${app##*/}/ebin"
done
cat >"$out/elixir/bin/elixir" <<'WRAPPER'
#!/bin/sh
set -eu
sdk=$(CDPATH='' cd "${0%/*}/../.." && pwd -P)
exec "$sdk/erlang/bin/erl" -noshell -elixir_root "$sdk/elixir/lib" \
    -pa "$sdk/elixir/lib/elixir/ebin" -s elixir start_cli -extra "$@"
WRAPPER
chmod 755 "$out/elixir/bin/elixir"

if grep -arlF '/nix/store/' "$out"; then
    printf '%s\n' 'Portable frontend still contains Nix store paths.' >&2
    exit 1
fi
true
