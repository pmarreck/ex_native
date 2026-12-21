{ pkgs, tools, browser }:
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
  cp ${browser.compiler}/bin/exn.wasm "$out"
  cp -R ${browser.compiler}/share/exnative/. "$out/licenses/"
  tar xzf ${wasi}
  cp package/dist/*.js "$out/wasi/"
  cp package/LICENSE-MIT "$out/licenses/browser-wasi-shim-MIT"
  for source in ${./samples}/*.ex; do
    name=$(basename "$source" .ex)
    mkdir -p "build-$name"
    pushd "build-$name"
    cp "$source" main.ex
    exn build main.ex --native --release --platform wasm32-wasip1 --out sdk.wasm
    wasmtime run -C cache=n --env EXN_BROWSER=1 --dir=. "$out/exn.wasm" emit-rust main.ex --native --out-dir "$name"
    test -s "$name/src/main.rs"
    if test -e "$name/wasm-error.txt"; then cat "$name/wasm-error.txt"; exit 1; fi
    case "$name" in
      fibonacci) arg=12 ;;
      pi) arg=50 ;;
      float) arg=131 ;;
      greeting) arg=Ada ;;
      macro|unicode) arg=café ;;
      *) exit 1 ;;
    esac
    wasmtime run -C cache=n sdk.wasm "$arg" >sdk.out
    wasmtime run -C cache=n "$name/program.wasm" "$arg" >browser.out
    diff -u sdk.out browser.out
    popd
  done
  cat build-fibonacci/browser.out | grep -Fx 144
  grep -Fx '3.14159265358979323846264338327950288419716939937510' build-pi/browser.out
  grep -Fx 'cos = 0.25785003253266964' build-float/browser.out
  cat build-greeting/browser.out | grep -Fx 'Hello, Ada!'
  cat build-macro/browser.out | grep -Fx 'café!'
  cat build-unicode/browser.out | diff -u <(printf 'true\n1.25\n') -
  cd "$out/licenses"
  find . -type f | sort >../licenses.txt
''
