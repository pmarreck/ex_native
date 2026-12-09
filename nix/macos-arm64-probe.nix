{
  pkgs, rust, compiler, elixir, erlang, frontend, vendor, coreMath, triple, rustflags,
}:
let
  layout = pkgs.writeText "exnative-macos-arm64-toolchain.json" (builtins.toJSON {
    version = 1;
    frontend = "frontend";
    elixir = "elixir/bin/elixir";
    erlang_bin = "erlang/bin";
    cargo = "rust/bin/cargo";
    rustc = "rust/bin/rustc";
    vendor = "vendor";
    core_math = "core-math";
    native = { inherit triple rustflags; };
  });
  stage = ''
    inputs="$sdk/lib/exnative"
    install -Dm755 ${compiler}/bin/exn "$sdk/bin/exn"
    install -Dm644 ${layout} "$inputs/toolchain.json"
    ln -s ${frontend} "$inputs/frontend"
    ln -s ${elixir} "$inputs/elixir"
    ln -s ${erlang} "$inputs/erlang"
    ln -s ${rust} "$inputs/rust"
    ln -s ${vendor} "$inputs/vendor"
    ln -s ${coreMath} "$inputs/core-math"
  '';
  development = pkgs.runCommand "exnative-macos-arm64-development" {
    nativeBuildInputs = [ pkgs.makeWrapper ];
  } ''
    sdk="$out"
    ${stage}
    wrapProgram "$out/bin/exn" \
      --prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.stdenv.cc ]} \
      --set-default DEVELOPER_DIR ${pkgs.apple-sdk} \
      --set-default SDKROOT ${pkgs.apple-sdk.sdkroot} \
      --set-default MACOSX_DEPLOYMENT_TARGET ${pkgs.stdenv.hostPlatform.darwinMinVersion}
  '';
  developmentCheck = pkgs.runCommand "exnative-macos-arm64-development-check" {
    allowSubstitutes = false;
    allowedReferences = [ ];
  } ''
    mkdir home
    env -i PATH=/usr/bin:/bin HOME="$PWD/home" TMPDIR="$PWD" LANG=en_US.UTF-8 \
      ERL_FLAGS='+S 2:2' ERL_CRASH_DUMP_SECONDS=0 CARGO_NET_OFFLINE=true \
      ${development}/bin/exn run ${../tests/m1/sdk-macro.ex} --native --release -- café >"$out"
    test "$(cat "$out")" = 'café!'
  '';
in
pkgs.stdenv.mkDerivation {
  pname = "exnative-macos-arm64-native-probe";
  version = "0.1.0";
  nativeBuildInputs = [ rust pkgs.file pkgs.cctools ];
  passthru = { inherit development developmentCheck; };
  allowSubstitutes = false;
  allowedReferences = [ ];
  strictDeps = true;
  dontUnpack = true;
  dontFixup = true;
  ERL_FLAGS = "+S 2:2";
  ERL_CRASH_DUMP_SECONDS = "0";
  LANG = "en_US.UTF-8";

  buildPhase = ''
    runHook preBuild
    test "$(uname -s)" = Darwin
    case "$(uname -m)" in arm64|aarch64) ;; *) exit 1 ;; esac
    test "${elixir.version}" = 1.20.5
    test "${erlang.version}" = 28.5.0.8
    export HOME="$TMPDIR/home" CARGO_NET_OFFLINE=true
    mkdir -p "$HOME"
    sdk="$PWD/development SDK"
    ${stage}

    "$sdk/bin/exn" --about | grep -F 'PF=macos-arm64 VARIANT=system'
    "$sdk/bin/exn" version --verbose | grep -F aarch64-apple-darwin
    "$sdk/bin/exn" check ${../tests/m1/macos-arm64-macro.ex} --native
    "$sdk/bin/exn" build ${../tests/m1/macos-arm64-macro.ex} --native --release --out macro-app
    text='café🍊'
    hash=$(printf '%s' "$text" | sha256sum)
    printf '%s|%s\n' "$text" "''${hash%% *}" > expected
    ./macro-app > app.stdout
    diff -u expected app.stdout
    "$sdk/bin/exn" run ${../tests/m1/sdk-macro.ex} --native --release -- café > run.stdout
    printf '%s\n' 'café!' > expected-run
    diff -u expected-run run.stdout

    /usr/bin/codesign --verify --strict "$sdk/bin/exn"
    /usr/bin/codesign --verify --strict macro-app
    file -b "$sdk/bin/exn" | grep -E 'Mach-O.*arm64'
    file -b macro-app | grep -E 'Mach-O.*arm64'
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    install -Dm755 "development SDK/bin/exn" "$out/bin/exn"
    install -Dm755 macro-app "$out/bin/macro-app"
    mkdir -p "$out/share/probe"
    cp app.stdout run.stdout "$out/share/probe/"
    uname -sm >"$out/share/probe/host.txt"
    for name in exn macro-app; do
      /usr/bin/codesign --verify --strict "$out/bin/$name"
      /usr/bin/codesign --display --verbose=2 "$out/bin/$name" 2>&1 |
        sed '/^Executable=/d' >"$out/share/probe/$name-signature.txt"
      grep -F 'Signature=adhoc' "$out/share/probe/$name-signature.txt"
      file -b "$out/bin/$name" >"$out/share/probe/$name-format.txt"
      otool -L "$out/bin/$name" | tail -n +2 >"$out/share/probe/$name-dylibs.txt"
      otool -l "$out/bin/$name" |
        awk '/cmd LC_BUILD_VERSION/{show=1} show && /platform|minos|sdk/{print} show && /ntools/{show=0}' >"$out/share/probe/$name-build-version.txt"
    done
    runHook postInstall
  '';
}
