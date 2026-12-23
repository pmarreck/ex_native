{ pkgs, acceptance, compiler, independentCompiler, rebar3 }:
let
  # Mix validates a Git dependency through its checkout metadata: the
  # configured origin URL and HEAD at the locked revision. fetchMixDeps keeps
  # only HEAD, and fetchgit's retained .git directories are not reproducible,
  # so fetch each locked tree without metadata and rebuild a shallow
  # repository from it plus the upstream commit object. Git verifies that the
  # commit hashes to the locked revision and names the fetched tree.
  #
  # The raw commit object is fetched at build time rather than tracked, since
  # its bytes carry upstream author metadata. Its SHA-1 fixes those bytes, so
  # the fixed-output hash is stable.
  commitObject = { name, url, rev, hash }: pkgs.runCommand "${name}-commit-${builtins.substring 0 7 rev}" {
    nativeBuildInputs = [ pkgs.git ];
    outputHashAlgo = null;
    outputHashMode = "flat";
    outputHash = hash;
    impureEnvVars = pkgs.lib.fetchers.proxyImpureEnvVars;
    GIT_SSL_CAINFO = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
  } ''
    export HOME=$TMPDIR GIT_CONFIG_NOSYSTEM=1
    git init --quiet repository
    git -C repository fetch --quiet --depth 1 --filter=tree:0 ${url} ${rev}
    git -C repository cat-file commit ${rev} > "$out"
    test "$(git -C repository hash-object -t commit --stdin < "$out")" = ${rev}
  '';
  gitAsset = { name, url, rev, sparse, hash, commitHash }: {
    inherit url rev sparse;
    source = pkgs.fetchgit { inherit url rev hash; };
    commit = commitObject { inherit name url rev; hash = commitHash; };
  };
  gitAssets = {
    daisyui = gitAsset {
      name = "daisyui";
      url = "https://github.com/saadeghi/daisyui.git";
      rev = "22ecff57f2c391b80a75617325748cf4d13fdf47";
      sparse = "packages/bundle";
      hash = "sha256-I2LI9VYVxQcvoMDgDWmvNyQToS1rFm12V167YxqDs24=";
      commitHash = "sha256-4YFcMDrLj/OZdbCyqr3aY5uCOCVISuRQ6WefmAIiyus=";
    };
    heroicons = gitAsset {
      name = "heroicons";
      url = "https://github.com/tailwindlabs/heroicons.git";
      rev = "0435d4ca364a608cc75e2f8683d374e55abbae26";
      sparse = "optimized";
      hash = "sha256-Jcxr1fSbmXO9bZKeg39Z/zVN0YJp17TX3LH5Us4lsZU=";
      commitHash = "sha256-OK962h9tECFnfBFM8Um3Bo7+KoZWhsI44v9D7wvPEOU=";
    };
  };
  gitAssetArguments = pkgs.lib.concatMapStringsSep " "
    (name: let a = gitAssets.${name}; in
      "${name} ${a.url} ${a.rev} ${a.sparse} ${a.source} ${a.commit}")
    (builtins.attrNames gitAssets);
  probe = pkgs.runCommand "exnative-phoenix-native-probe" {
    # A developer's Mix finds installed Hex the same way.
    nativeBuildInputs = [ compiler acceptance.elixir acceptance.hex pkgs.git pkgs.jq pkgs.diffutils pkgs.bc ];
    LANG = "C.UTF-8";
    MIX_REBAR3 = "${rebar3}/bin/rebar3";
  } ''
    bash ${../tests/phoenix/native-probe.sh} ${acceptance.source} ${acceptance.dependencies} "$out" \
      ${../tests/phoenix/git-assets.sh} ${../frontend} ${../tests/phoenix/frontend-profile.exs} ${gitAssetArguments}
  '';
  # The same probe for the actor target, which a Phoenix server needs.
  actorProbe = probe.overrideAttrs (_: {
    name = "exnative-phoenix-actor-probe";
    PROBE_TARGET = "actor";
  });
  # Pure Rust-frontend actor probe with zero BEAM/Elixir/Mix tools in scope.
  rustActorProbe = pkgs.runCommand "exnative-phoenix-rust-actor-probe" {
    nativeBuildInputs = [ independentCompiler pkgs.git pkgs.jq pkgs.diffutils pkgs.bc ];
    LANG = "C.UTF-8";
  } ''
    bash ${../tests/phoenix/rust-actor-probe.sh} ${acceptance.source} ${acceptance.dependencies} "$out" \
      ${../tests/phoenix/git-assets.sh} ${gitAssetArguments}
  '';
  # Everything the native entry reaches outside the captured Elixir code.
  inventory = pkgs.runCommand "exnative-phoenix-native-inventory" {
    nativeBuildInputs = [ acceptance.elixir ];
    LANG = "C.UTF-8";
  } ''
    cd ${probe}
    elixir ${../tests/phoenix/inventory.exs} ${../frontend/reach.exs} lib ExNativePhoenix.Reference.main/0 "$out"
  '';
in
{
  inherit gitAssets probe actorProbe rustActorProbe inventory;
}
