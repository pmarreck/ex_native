{ pkgs, compiler, elixir, erlang }:
let
  otp = pkgs.fetchurl {
    url = "https://github.com/erlang/otp/releases/download/OTP-${erlang.version}/otp_win64_${erlang.version}.zip";
    sha256 = "f5f8d8179f3e8594d2f9bdb742f854db6671d9e06a89cf03a6beac79c91df07b";
  };
  elixirZip = pkgs.fetchurl {
    url = "https://github.com/elixir-lang/elixir/releases/download/v${elixir.version}/elixir-otp-28.zip";
    sha256 = "47720f3b11a66bbebeeabb4af045c35084b3f9544bb82d9e67d78d3f77e45c09";
  };
  layout = pkgs.writeText "exnative-windows-frontend-toolchain.json" (builtins.toJSON {
    version = 1;
    frontend = "frontend";
    elixir = "elixir/bin/elixir.bat";
    erlang_bin = "erlang/bin";
    cargo = "rust/bin/cargo.exe";
    rustc = "rust/bin/rustc.exe";
    vendor = "vendor";
    core_math = "core-math";
    native = {
      triple = "x86_64-pc-windows-gnu";
      rustflags = [ ];
    };
  });
in
pkgs.runCommand "exnative-windows-amd64-frontend-fixture" {
  nativeBuildInputs = [ pkgs.unzip ];
  allowedReferences = [ ];
} ''
  set -euo pipefail
  sdk="$out/lib/exnative"
  install -Dm755 ${compiler}/bin/exn.exe "$out/bin/exn.exe"
  install -Dm644 ${layout} "$sdk/toolchain.json"
  cp -R ${../frontend} "$sdk/frontend"
  mkdir -p "$sdk/elixir" "$sdk/erlang"
  unzip -q ${otp} 'bin/*' 'erts-*/bin/*' 'lib/*/ebin/*' 'lib/*/priv/*' 'releases/*' 'INSTALL.txt' \
    -x '*.pdb' '*/beam.debug.smp.dll' -d "$sdk/erlang"
  unzip -q ${elixirZip} 'bin/*' 'lib/*/ebin/*' -d "$sdk/elixir"
  install -m644 ${elixir}/lib/elixir/lib/mix/ebin/Elixir.Mix.Sync.Lock.beam \
    "$sdk/elixir/lib/mix/ebin/Elixir.Mix.Sync.Lock.beam"
  test -f "$sdk/elixir/bin/elixir.bat"
  test -f "$sdk/erlang/bin/erl.exe"
  erts=("$sdk/erlang"/erts-*/bin/beam.smp.dll)
  (( ''${#erts[@]} == 1 ))
  test -f "''${erts[0]}"
  install -Dm644 ${elixir.src}/LICENSE "$out/share/notices/Elixir-LICENSE"
  install -Dm644 ${erlang.src}/LICENSE.txt "$out/share/notices/OTP-LICENSE"
  if grep -arlF '/nix/store/' "$out"; then
    printf '%s\n' 'The Windows frontend contains an embedded Nix store path.' >&2
    exit 1
  fi
  true
''
