{ pkgs, sdk, compilerNotices, cargoChannel, callbackProject, withDevelopmentLinker ? false }:
let
  files = {
    macro = ../tests/m1/macos-arm64-macro.ex;
    argv = ../tests/m1/sdk-macro.ex;
    runtime = ../tests/m1/macos-sdk-runtime.ex;
    udp = ../tests/networking/darwin-udp-limit.ex;
    jit = ../tests/m1/sdk-jit.ex;
  };
  networkLinker = pkgs.writeShellScriptBin "cc" ''
    exec ${pkgs.stdenv.cc}/bin/cc -L${pkgs.lib.getLib pkgs.libiconv}/lib "$@"
  '';
in
pkgs.runCommand (if withDevelopmentLinker then "exnative-macos-sdk-link-check" else "exnative-macos-sdk-check") {
  nativeBuildInputs = [ pkgs.cctools pkgs.file ];
  allowSubstitutes = false;
  allowedReferences = [ ];
  __darwinAllowLocalNetworking = withDevelopmentLinker;
} (''
  test "$(uname -s -m)" = 'Darwin arm64'
  root="$PWD/moved macOS SDK"
  sdk="$root/lib/exnative"
  rust="$sdk/rust"
  exn="$root/bin/exn"
  mkdir -p "$out" "$root" home temp
  cp -pR ${sdk}/. "$root/"
  diff -r -- ${compilerNotices} "$root/share/exnative/notices/compiler"
  cp -p ${files.macro} macro.ex
  cp -p ${files.argv} argv.ex
  cp -p ${files.runtime} runtime.ex
  home="$PWD/home"
  temp="$PWD/temp"
  clean() {
    env -i PATH=/usr/bin:/bin HOME="$home" TMPDIR="$temp" LANG=en_US.UTF-8 \
      ERL_FLAGS='+S 2:2' ERL_CRASH_DUMP_SECONDS=0 CARGO_NET_OFFLINE=true "$@"
  }
  if clean /bin/sh -c 'command -v nix'; then
    printf '%s\n' 'Nix is on the application PATH.' >&2
    exit 1
  fi
  clean "$exn" --about > "$out/about.txt"
  grep -F 'PF=macos-arm64 VARIANT=system' "$out/about.txt"
  clean "$rust/bin/rustc" --version --verbose > "$out/rustc.txt"
  clean "$rust/bin/cargo" --version > "$out/cargo.txt"
  grep -F 'host: aarch64-apple-darwin' "$out/rustc.txt"
  grep -F '${cargoChannel}' "$out/rustc.txt"
  actual_sysroot=$(clean "$rust/bin/rustc" --print sysroot)
  expected_sysroot=$(realpath -- "$rust")
  if [[ $actual_sysroot != "$expected_sysroot" ]]; then
    printf 'Unexpected Rust sysroot %s, expected %s\n' "$actual_sysroot" "$expected_sysroot" >&2
    exit 1
  fi
  clean "$exn" check macro.ex --native > "$out/check.txt"
  clean "$exn" emit-rust macro.ex --native --out-dir generated > "$out/emit.txt"
  literal=$(printf '%s' 'café🍊|f5d41c656499b4c459bf1e3f6c13e2bc4425ca9c7058a720ca7ba45483c4a136' |
    od -An -v -t u1 | xargs | sed 's/ /, /g')
  if ! grep -F "&[$literal]" generated/src/main.rs > "$out/captured-literal.txt"; then
    grep -F "&[" generated/src/main.rs | head -n 8 >&2 || true
    exit 1
  fi
  /usr/bin/codesign --verify --strict "$exn"
  otool -L "$exn" | tail -n +2 > "$out/exn.dylibs.txt"
  for tool in "$rust/bin/rustc" "$rust/bin/cargo"; do
    /usr/bin/codesign --verify --strict "$tool"
    name=$(basename "$tool")
    otool -l "$tool" |
      awk '/cmd LC_BUILD_VERSION/{show=1} show && /platform|minos|sdk/{print} show && /ntools/{show=0}' \
      > "$out/$name.build-version.txt"
  done
'' + pkgs.lib.optionalString withDevelopmentLinker ''
  # The probe supplies the existing development linker. It stays outside the SDK.
  development_path=${pkgs.lib.makeBinPath [ pkgs.stdenv.cc ]}
  development() {
    env -i PATH="$development_path:/usr/bin:/bin" \
      HOME="$home" TMPDIR="$temp" LANG=en_US.UTF-8 \
      ERL_FLAGS='+S 2:2' ERL_CRASH_DUMP_SECONDS=0 CARGO_NET_OFFLINE=true \
      DEVELOPER_DIR=${pkgs.apple-sdk} SDKROOT=${pkgs.apple-sdk.sdkroot} \
      MACOSX_DEPLOYMENT_TARGET=${pkgs.stdenv.hostPlatform.darwinMinVersion} "$@"
  }
  development "$exn" build macro.ex --native --release --out macro-app
  clean ./macro-app > "$out/macro.txt"
  text='café🍊'
  hash=$(printf '%s' "$text" | sha256sum)
  printf '%s|%s\n' "$text" "''${hash%% *}" | diff -u - "$out/macro.txt"

  development "$exn" run argv.ex --native --release -- café > "$out/argv.txt"
  printf '%s\n' 'café!' | diff -u - "$out/argv.txt"
  development "$exn" run runtime.ex --native --release -- café > "$out/runtime.txt"
  printf '%s\n' true 1.25 | diff -u - "$out/runtime.txt"
  cp ${../tests/m1/sdk-capabilities.ex} sdk-capabilities.ex
  mkdir "$out/capabilities"
  development "$exn" build sdk-capabilities.ex --native --release --out probe \
    --print-reachability > "$out/capabilities/graph"
  /usr/bin/codesign --verify --strict probe
  file -b probe | grep -E 'Mach-O.*arm64'
  for input in missing present; do
    clean ./probe "$input" > "$out/capabilities/$input"
  done
  echo macos-arm64 > "$out/capabilities/platform"
  for profile in small fast; do
    development "$exn" build runtime.ex --native "--$profile" --out "$profile-app"
    /usr/bin/codesign --verify --strict "$profile-app"
    file -b "$profile-app" | grep -E 'Mach-O.*arm64'
    if grep -aFq '/nix/store/' "$profile-app"; then
      printf 'A store path escaped into the %s application\n' "$profile" >&2
      exit 1
    fi
    clean "./$profile-app" café > "$out/$profile.txt"
    diff -u "$out/runtime.txt" "$out/$profile.txt"
  done
  /usr/bin/codesign --verify --strict macro-app
  file -b macro-app | grep -E 'Mach-O.*arm64' > "$out/app.format.txt"
  otool -L macro-app | tail -n +2 > "$out/app.dylibs.txt"
  if grep -aFq '/nix/store/' macro-app; then
    printf '%s\n' 'Compiled application contains a Nix store path.' >&2
    exit 1
  fi

  cp -p ${files.udp} udp.ex
  max_datagram=$(/usr/sbin/sysctl -n net.inet.udp.maxdgram)
  if ((max_datagram < 1 || max_datagram >= 65507)); then
    printf '%s\n' 'UDP errno qualification requires a kernel datagram limit below 65507.' >&2
    exit 1
  fi
  size=$((max_datagram + 1))
  printf '%s\n' "$max_datagram" > "$out/udp-kernel-limit.txt"
  # This SDK propagates libiconv separately. The clean linker environment supplies it explicitly.
  development_path=${pkgs.lib.makeBinPath [ networkLinker pkgs.stdenv.cc ]}
  (
    cp ${../tests/m4}/{cons.ex,cons.expected} .
    source ${../tests/m4/cons-sdk.sh}
  )
  (
    callback_project=${callbackProject}
    send_file() { cp "$1" "$out/capabilities/"; }
    started=$SECONDS
    source ${../tests/m1/callback-traces-sdk.sh}
    echo "macOS callback trace builds and runs took $((SECONDS - started)) seconds"
  )
  development "$exn" build udp.ex --actor --release --workers 1 --out udp-app
  cp -R ${../tests/tls/startup} tls-startup
  development CC=/unavailable CMAKE=/unavailable "$exn" build tls-startup --actor \
    --entry Service.main/0 --release --workers 4 --out tls-app \
    --print-reachability > "$out/capabilities/tls-graph"
  /usr/bin/codesign --verify --strict tls-app
  clean ./tls-app > "$out/tls.native.txt"
  printf '%s\n' 'TLS ready' 'TLS restarted' | diff -u - "$out/tls.native.txt"
  for profile in small fast; do
    development CC=/unavailable CMAKE=/unavailable "$exn" build tls-startup --actor \
      --entry Service.main/0 "--$profile" --workers 1 --out "tls-$profile"
    /usr/bin/codesign --verify --strict "tls-$profile"
    clean "./tls-$profile" > "$out/tls.$profile.txt"
    diff -u "$out/tls.native.txt" "$out/tls.$profile.txt"
  done
  cp -p ${files.jit} jit.ex
  development "$exn" build jit.ex --actor --entry SdkJit.main/0 --warnings-as-errors --workers 4 --out jit-app \
    --print-reachability > "$out/capabilities/jit-graph"
  /usr/bin/codesign --verify --strict jit-app
  printf -v repeated '%032768d' 0
  clean ./jit-app "''${repeated//0/a}" > "$out/jit.native.txt"
  printf '%s\n' '[2080, 2080, 2080, 2080]' 'shared JIT matched' | diff -u - "$out/jit.native.txt"
  development "$exn" build jit.ex --actor --entry SdkJit.main/0 --fast --warnings-as-errors --workers 4 --out jit-fast
  /usr/bin/codesign --verify --strict jit-fast
  clean MIMALLOC_VERBOSE=1 ./jit-fast "''${repeated//0/a}" > "$out/jit.fast.txt" 2> allocator.log
  diff -u "$out/jit.native.txt" "$out/jit.fast.txt"
  grep -q 'mimalloc:' allocator.log || { cat allocator.log >&2; exit 1; }
  clean ./udp-app "$size" > "$out/udp.native.txt"
  printf '%s\n' '{:error, :emsgsize}' 'received ok' | diff -u - "$out/udp.native.txt"
  /usr/bin/codesign --verify --strict udp-app
  otool -L udp-app | tail -n +2 > "$out/udp.dylibs.txt"
  if grep -aFq '/nix/store/' udp-app; then
    printf '%s\n' 'Compiled UDP application contains a Nix store path.' >&2
    exit 1
  fi
'')
