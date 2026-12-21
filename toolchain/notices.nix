{ pkgs }:
let
  notice = name: path: sha256:
    let file = pkgs.fetchurl { url = "https://raw.githubusercontent.com/${path}"; inherit sha256; };
    in ''cp ${file} "$out/licenses/${name}"'';
  rust = "rust-lang/rust/1.83.0";
  builder = "oligamiq/rust_wasm/0baad04e238b73a2c78f9bacfd88e27d686f942a";
in pkgs.lib.concatStringsSep "\n" [
  (notice "rust-COPYRIGHT" "${rust}/COPYRIGHT" "bd0581fef622b3d8b25836cf70feb7e1a7a6171ea9e440b46dfda74c46a0ed0d")
  (notice "rust-MIT" "${rust}/LICENSE-MIT" "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3")
  (notice "rust-APACHE" "${rust}/LICENSE-APACHE" "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a")
  (notice "rust-wasm-MIT" "${builder}/LICENSE-MIT" "041d61376af334704a4fb0af0618632f82680b1bab0334c2fbae1de5b0ae6003")
  (notice "rust-wasm-APACHE" "${builder}/LICENSE-APACHE" "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30")
  (notice "LLVM" "llvm/llvm-project/llvmorg-19.1.1/llvm/LICENSE.TXT" "8d85c1057d742e597985c7d4e6320b015a9139385cff4cbae06ffc0ebe89afee")
]
