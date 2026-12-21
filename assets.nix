{ pkgs, tools }:
let
  # Browsers supply WebAssembly but no Preview 1 filesystem or stdio.
  wasi = pkgs.fetchurl {
    url = "https://registry.npmjs.org/@bjorn3/browser_wasi_shim/-/browser_wasi_shim-0.4.2.tgz";
    hash = "sha512-/iHkCVUG3VbcbmEHn5iIUpIrh7a7WPiwZ3sHy4HZKZzBdSadwdddYDZAII2zBvQYV0Lfi8naZngPCN7WPHI/hA==";
  };
in pkgs.runCommand "exnative-playground-assets" {
  nativeBuildInputs = [ tools.sdk-linux-amd64 pkgs.wasmtime ];
  allowedReferences = [];
} ''
  export HOME=$TMPDIR
  mkdir -p "$out"/{licenses,wasi}
  cp ${tools.compiler-wasi}/bin/exn.wasm "$out"
  cp -R ${tools.compiler-wasi}/share/exnative/. "$out/licenses/"
  tar xzf ${wasi}
  cp package/dist/*.js "$out/wasi/"
  cp package/LICENSE-MIT "$out/licenses/browser-wasi-shim-MIT"
  for source in ${./samples}/*.ex; do
    name=$(basename "$source" .ex)
    mkdir -p "build-$name"
    pushd "build-$name"
    cp "$source" main.ex
    exn build main.ex --native --release --platform wasm32-wasip1 --out "$out/$name.wasm"
    wasmtime run -C cache=n --dir=. "$out/exn.wasm" emit-rust main.ex --native --out-dir "$name"
    sha256sum "$name/src/main.rs" | cut -d' ' -f1 >"$out/$name.sha256"
    popd
  done
  wasmtime run -C cache=n "$out/fibonacci.wasm" 12 | grep -Fx 144
  wasmtime run -C cache=n "$out/greeting.wasm" Ada | grep -Fx 'Hello, Ada!'
  wasmtime run -C cache=n "$out/macro.wasm" café | grep -Fx 'café!'
  wasmtime run -C cache=n "$out/unicode.wasm" café | diff -u <(printf 'true\n1.25\n') -
  cd "$out/licenses"
  find . -type f | sort >../licenses.txt
''
