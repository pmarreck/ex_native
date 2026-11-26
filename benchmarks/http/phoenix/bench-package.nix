{ pkgs }:
let
  beam = pkgs.beam28Packages.overrideScope (_: prev: { elixir = prev.elixir_1_20; });
  pname = "exnative-phoenix-benchmark";
  version = "0.1.0";
  src = pkgs.lib.fileset.toSource {
    root = ./.;
    fileset = pkgs.lib.fileset.unions [ ./mix.exs ./mix.lock ./lib ./config ];
  };
in
beam.mixRelease {
  inherit pname version src;
  mixFodDeps = beam.fetchMixDeps {
    pname = "${pname}-hex";
    inherit version src;
    hash = "sha256-33WzP4iXIQiI9YdgtebqyPmcRsGjvYKINcvvAgfAlxc=";
  };
}
