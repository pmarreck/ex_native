# Offline, sandboxed production build of the playground with nixpkgs' Elm.
#
# elm-srcs.nix pins every package elm.json names. Regenerate it whenever
# elm.json changes (`elm2nix convert > elm-srcs.nix`). Evaluation fails if it is
# stale or if elm.json's "elm-version" differs from nixpkgs' compiler; see
# nix/elm-home.nix. checks.nix runs the formatter, tests and elm-review.
{ pkgs, tools, browser, compiler }:
let
  elm = pkgs.elmPackages.elm;
  # GitHub archive inputs provide the revision but omit its history.
  # A new pin must supply its own yolo commit count.
  counts = builtins.fromJSON (builtins.readFile ./nix/compiler-count.json);
  count = counts.${compiler.rev} or (throw "Missing yolo commit count for ${compiler.rev}");
  compilerBuild = "r${toString count}-${builtins.substring 0 6 compiler.rev}";
in
pkgs.stdenvNoCC.mkDerivation {
  pname = "exnative-playground";
  version = "0.1.0";
  src = pkgs.lib.fileset.toSource {
    root = ./.;
    fileset = pkgs.lib.fileset.unions [ ./elm.json ./src ];
  };
  nativeBuildInputs = [ elm pkgs.uglify-js ];
  buildPhase = import ./nix/elm-home.nix {
    inherit pkgs elm;
    projects = [{ elmJson = ./elm.json; sources = import ./elm-srcs.nix; }];
  } + ''
    elm make src/Main.elm --optimize --output=elm.js
    uglifyjs elm.js --compress "pure_funcs=[F2,F3,F4,F5,F6,F7,F8,F9,A2,A3,A4,A5,A6,A7,A8,A9],pure_getters,keep_fargs=false,unsafe_comps,unsafe" \
      | uglifyjs --mangle --output elm.min.js
  '';
  installPhase = ''
    mkdir -p $out
    cp elm.min.js $out/
    cp -R ${./static}/. $out/
    substitute ${./index.html.in} "$out/index.html" \
      --replace-fail '@compilerRevision@' '${compiler.rev}' \
      --replace-fail '@compilerBuild@' '${compilerBuild}'
    cp -R ${import ./assets.nix { inherit pkgs tools browser compiler; }} $out/assets
    # Bundle WASI with the restartable runner so it works offline after termination.
    (cd "$out" && ${pkgs.esbuild}/bin/esbuild --bundle --minify --outfile=runner.js < ${./runner.js})
    cp ${pkgs.writeText "examples.json" (builtins.toJSON (import ./examples.nix))} $out/examples.json
    ( cd "$out/assets/licenses"; while IFS= read -r f; do printf "\n%s\n\n" "$f"; cat "$f"; done <../licenses.txt ) >"$out/notices.txt"
    touch $out/.nojekyll
  '';
}
