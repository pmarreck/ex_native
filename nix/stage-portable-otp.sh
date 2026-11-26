#!/usr/bin/env bash
# shellcheck disable=SC2154
# Lowercase package paths and out are declared by portable-otp.nix.
set -euo pipefail

metadata_fix=$1
loader_name=${loaderName:-ld-musl-x86_64.so.1}
otp=$erlang/lib/erlang
dest=$out/erlang
runtime=$dest/runtime
shopt -s nullglob
erts=("$otp"/erts-*)
(( ${#erts[@]} == 1 ))
erts_name=${erts[0]##*/}
crypto_nifs=("$otp"/lib/crypto-*/priv/lib/crypto.so)
if (( ${#crypto_nifs[@]} != 1 )); then
    printf '%s\n' 'Expected a single OTP crypto NIF.' >&2
    exit 1
fi

mkdir -p "$dest/bin" "$dest/lib" "$dest/$erts_name/bin" "$runtime" "$out/elixir/bin"
cp -R --no-preserve=mode "$otp/releases" "$dest/releases"
cp -RL --no-preserve=mode "$otp/bin/start.boot" "$dest/bin/start.boot"

for app in "$otp"/lib/*; do
    app_dir="$dest/lib/${app##*/}"
    mkdir -p "$app_dir"
    for tree in ebin include priv; do
        if [[ -d $app/$tree ]]; then
            cp -R --no-preserve=mode "$app/$tree" "$app_dir/"
        fi
    done
done

# Install the executable support programs and ERTS's own BEAM modules.
for name in beam.smp erlexec erl_child_setup inet_gethost epmd heart; do
    install -m755 "${erts[0]}/bin/$name" "$dest/$erts_name/bin/$name"
done

install -m755 "$libc/lib/libc.so" "$runtime/libc.so"
ln -s libc.so "$runtime/$loader_name"
install -m755 "$ncurses/lib/libncursesw.so.6" "$runtime/libncursesw.so.6"
install -m755 "$zlib/lib/libz.so.1" "$runtime/libz.so.1"
install -m755 "$gcc/lib/libstdc++.so.6" "$runtime/libstdc++.so.6"
install -m755 "$gcc/lib/libgcc_s.so.1" "$runtime/libgcc_s.so.1"
if [[ ${bundleLibatomic:-0} == 1 ]]; then
    install -m755 "$gcc/lib/libatomic.so.1" "$runtime/libatomic.so.1"
fi
install -m755 "$openssl/lib/libcrypto.so.3" "$runtime/libcrypto.so.3"
cp -R --no-preserve=mode "$openssl/lib/ossl-modules" "$runtime/ossl-modules"
chmod -R u+w "$dest"

# Rebuild the Nixpkgs-patched os_mon helper with a conventional shell.
if [[ ${rebuildDisksup:-1} == 1 ]]; then
    disk_source=("$otp"/lib/os_mon-*/src/disksup.erl)
    (( ${#disk_source[@]} == 1 ))
    disk_app=${disk_source[0]%/src/disksup.erl}
    sed -E 's@"/nix/store/[^"]+/bin/(bash|sh) -s disksup@"/bin/sh -s disksup@' \
        "${disk_source[0]}" > disksup.erl
    ERL_FLAGS='+S 2:2' "${erlcPackage:-$erlang}/bin/erlc" +deterministic -o "$dest/lib/${disk_app##*/}/ebin" disksup.erl
fi

find "$dest" -type f -print0 > portable-otp-paths
while IFS= read -r -d '' file; do
    magic=
    IFS= read -rN 4 magic < "$file" || true
    if [[ $magic == "#!"* ]] && grep -aq '/nix/store/' "$file"; then
        sed -Ei '1s@^#! */nix/store/[^ ]+/bin/(sh|bash).*$@#!/bin/sh@' "$file"
    fi
    if ! readelf -h "$file" >/dev/null 2>&1; then
        continue
    fi
    old_rpath=$(patchelf --print-rpath "$file")
    old_interp=$(patchelf --print-interpreter "$file" 2>/dev/null || true)
    if [[ -n $old_rpath ]]; then patchelf --remove-rpath "$file"; fi
    stale_interp=
    if [[ -n $old_interp && $old_interp != "/lib/$loader_name" ]]; then
        # The shell wrapper invokes the bundled interpreter explicitly.
        patchelf --set-interpreter "/lib/$loader_name" "$file"
        stale_interp=$old_interp
    fi
    luajit "$metadata_fix" "$file" "$old_rpath" "$stale_interp" "$ncurses"

    if [[ -n $old_interp ]]; then
        loader=$(realpath --relative-to="${file%/*}" "$runtime")
        name=${file##*/}
        mv "$file" "${file%/*}/.$name.elf"
        cat >"$file" <<WRAPPER
#!/bin/sh
set -eu
dir=\$(CDPATH= cd "\${0%/*}" && pwd -P)
runtime=\$dir/$loader
unset LD_LIBRARY_PATH LD_PRELOAD
exec "\$runtime/$loader_name" --library-path "\$runtime" \
    --argv0 "\$0" "\$dir/.$name.elf" "\$@"
WRAPPER
        chmod 755 "$file"
    fi
done < portable-otp-paths

cat >"$dest/bin/erl" <<WRAPPER
#!/bin/sh
set -eu
ROOTDIR=\$(CDPATH= cd "\${0%/*}/.." && pwd -P)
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
    cp -R --no-preserve=mode "$app/ebin" "$out/elixir/lib/${app##*/}/ebin"
done

cat >"$out/elixir/bin/elixir" <<'WRAPPER'
#!/bin/sh
set -eu
sdk=$(CDPATH= cd "${0%/*}/../.." && pwd -P)
exec "$sdk/erlang/bin/erl" -noshell -elixir_root "$sdk/elixir/lib" \
    -pa "$sdk/elixir/lib/elixir/ebin" -s elixir start_cli -extra "$@"
WRAPPER
chmod 755 "$out/elixir/bin/elixir"

if [[ ${normalizeParserBeams:-0} == 1 ]]; then
    ERL_FLAGS='+S 2:2' ELIXIR_ERL_OPTIONS=+fnu \
        "$elixir/bin/elixir" "$2" "$dest" "$erlcPackage/lib/erlang"
fi

if grep -arlF '/nix/store/' "$out"; then
    printf '%s\n' 'Portable frontend still contains Nix store paths.' >&2
    exit 1
fi
