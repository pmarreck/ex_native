{ pkgs, rust, elixir, erlang, tlsStartup }:
let
  cc = pkgs.pkgsMusl.stdenv.cc;
  vendor = pkgs.rustPlatform.importCargoLock {
    lockFile = ../crates/exnative-tls/Cargo.lock;
  };
  peers = pkgs.runCommandCC "exnative-tls-policy-peers" {
    nativeBuildInputs = [ rust pkgs.cmake pkgs.perl pkgs.binutils ];
    CARGO_BUILD_TARGET = "x86_64-unknown-linux-musl";
    CC_x86_64_unknown_linux_musl = "${cc}/bin/cc";
    AR_x86_64_unknown_linux_musl = "${cc}/bin/ar";
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS = "-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes";
  } ''
    export CARGO_HOME="$TMPDIR/cargo" CARGO_TARGET_DIR="$TMPDIR/target"
    mkdir -p "$CARGO_HOME"
    cat > "$CARGO_HOME/config.toml" <<'EOF'
    [source.crates-io]
    replace-with = "vendored"
    [source.vendored]
    directory = "${vendor}"
    EOF
    cd ${../crates/exnative-tls}
    export CARGO_BUILD_JOBS="$NIX_BUILD_CORES"
    cargo fmt --all --check
    cargo clippy --frozen --all-targets -- -D warnings
    cargo test --frozen
    cargo build --frozen --examples
    mkdir "$out"
    for peer in peer listener transfer loopback; do
      cp "$CARGO_TARGET_DIR/$CARGO_BUILD_TARGET/debug/examples/$peer" "$out/"
      readelf -d "$out/$peer" > "$TMPDIR/dynamic.txt"
      if grep NEEDED "$TMPDIR/dynamic.txt"; then
        echo "TLS policy check requires a static executable" >&2
        exit 1
      fi
    done
  '';
in pkgs.runCommand "exnative-tls-policy" {
  nativeBuildInputs = [ elixir erlang pkgs.openssl ];
} ''
  # Test credentials live only in this builder. No keys in store outputs.
  umask 077
  test -f ${tlsStartup}
  export ERL_FLAGS="+S 2:2 +SDcpu 1 +SDio 1 +fnu"
  bash ${../tests/tls/certificates.sh}
  ${peers}/listener 13 direct server.pem ip.key localhost mismatched_key
  ${peers}/transfer
  ${peers}/loopback
  elixir ${../tests/tls/policy.exs} ${peers}
  TEST_TOKIO_TLS=1 elixir ${../tests/tls/policy.exs} ${peers}
  ${peers}/peer ${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt
  touch "$out"
''
