{ pkgs }:
let
  beam = pkgs.beam28Packages.overrideScope (_: prev: { elixir = prev.elixir_1_20; });
  elixir = beam.elixir;
  counterSource = pkgs.lib.fileset.toSource {
    root = ../examples/phoenix-counter;
    fileset = pkgs.lib.fileset.unions [
      ../examples/phoenix-counter/lib
      ../examples/phoenix-counter/priv
    ];
  };
  generator = pkgs.stdenvNoCC.mkDerivation {
    pname = "exnative-phoenix-generator";
    version = "1.8.17";
    src = pkgs.fetchurl {
      url = "https://repo.hex.pm/tarballs/phx_new-1.8.17.tar";
      hash = "sha256-QPQ+cEAL/uo4PEONHdux2912PNrXvueMPzUK9oc3Fw8=";
    };
    strictDeps = true;
    nativeBuildInputs = [ elixir beam.hex ];
    unpackPhase = ''
      mkdir source
      tar -xf "$src" -C source
      tar -xzf source/contents.tar.gz -C source
      cd source
    '';
    configurePhase = ''
      export HOME="$TMPDIR/home"
      export MIX_HOME="$HOME/mix"
      export ERL_FLAGS="+S 2:2"
      export ELIXIR_ERL_OPTIONS="+fnu"
      export MIX_ENV=prod
      export HEX_OFFLINE=1
      mkdir -p "$MIX_HOME"
    '';
    buildPhase = ''
      mix archive.build --output phx_new.ez
    '';
    installPhase = ''
      mkdir "$out"
      install -m644 phx_new.ez "$out/phx_new.ez"
    '';
  };
  generatedSource = pkgs.runCommand "exnative-phoenix-generated-source" {
    nativeBuildInputs = [ elixir pkgs.diffutils ];
    allowedReferences = [ ];
  } ''
    export HOME="$TMPDIR/home"
    export MIX_HOME="$HOME/mix"
    export MIX_ARCHIVES="$MIX_HOME/archives"
    export ERL_FLAGS="+S 2:2"
    export ELIXIR_ERL_OPTIONS="+fnu"
    mkdir -p "$MIX_ARCHIVES"
    mix archive.install --force ${generator}/phx_new.ez
    for pass in first second; do
      mkdir "$pass"
      (
        cd "$pass"
        mix phx.new exnative_phoenix --module ExNativePhoenix --app exnative_phoenix \
          --database postgres --no-install --no-version-check --no-agents-md
        elixir ${../tests/phoenix/normalize.exs} exnative_phoenix
      )
    done
    diff -ru first/exnative_phoenix second/exnative_phoenix
    test -f first/exnative_phoenix/lib/exnative_phoenix/repo.ex
    test -f first/exnative_phoenix/lib/exnative_phoenix_web/components/core_components.ex
    test -f first/exnative_phoenix/lib/exnative_phoenix_web/controllers/page_html/home.html.heex
    test -f first/exnative_phoenix/assets/js/app.js
    mv first/exnative_phoenix "$out"
  '';
  source = pkgs.runCommand "exnative-phoenix-acceptance-source" { } ''
    mkdir "$out"
    cp -r --no-preserve=mode,ownership ${generatedSource}/. "$out/"
    cp ${../tests/phoenix/mix.lock} "$out/mix.lock"
    cp -r --no-preserve=mode,ownership ${counterSource}/. "$out/"
    mkdir -p "$out/test/exnative_phoenix_web/live" "$out/test/exnative_phoenix"
    cp ${../tests/phoenix/counter_live_test.exs} "$out/test/exnative_phoenix_web/live/counter_live_test.exs"
    cp ${../tests/phoenix/counters_test.exs} "$out/test/exnative_phoenix/counters_test.exs"
    substituteInPlace "$out/lib/exnative_phoenix_web/router.ex" \
      --replace-fail 'get "/", PageController, :home' 'get "/", PageController, :home
    live "/counter", CounterLive'
  '';
  dependencies = beam.fetchMixDeps {
    pname = "exnative-phoenix-acceptance-dependencies";
    version = "1.8.17";
    src = source;
    mixEnv = "test";
    hash = "sha256-XYu6K9qrsJy+p1kHGaRwHWbjvZ/vGzIf+z3/3dX7WFM=";
    env.ERL_FLAGS = "+S 2:2";
    # Resolve the root project's development and test dependencies as well.
    # The fetcher normally passes --only $MIX_ENV.
    preInstall = ''
      unset MIX_ENV
    '';
    postInstall = ''
      cp mix.lock "$out/exnative.fixture.lock"
    '';
  };
  lexbor = pkgs.stdenv.mkDerivation {
    pname = "exnative-phoenix-test-lexbor";
    version = "2.5.0-244b849";
    src = pkgs.fetchFromGitHub {
      owner = "lexbor";
      repo = "lexbor";
      rev = "244b84956a6dc7eec293781d051354f351274c46";
      hash = "sha256-Oup/lGU8a9Dqfho4Llg39t9Y9n4xfUmGk0772OkpnLQ=";
    };
    nativeBuildInputs = [ pkgs.cmake ];
    cmakeFlags = [
      "-DLEXBOR_BUILD_SHARED=OFF"
      "-DLEXBOR_BUILD_STATIC=ON"
      "-DLEXBOR_BUILD_SEPARATELY=OFF"
      "-DCMAKE_POSITION_INDEPENDENT_CODE=ON"
      "-DCMAKE_POLICY_VERSION_MINIMUM=3.5"
    ];
    meta.license = pkgs.lib.licenses.asl20;
  };
  reference = beam.mixRelease {
    pname = "exnative-phoenix-reference";
    version = "0.1.0";
    src = source;
    mixFodDeps = dependencies;
    enableDebugInfo = true;
    env.ERL_FLAGS = "+S 2:2";
    env.ELIXIR_ERL_OPTIONS = "+fnu";
    postConfigure = ''
      cat >> config/config.exs <<'ELIXIR'
      config :esbuild, path: "${pkgs.esbuild}/bin/esbuild", version: "${pkgs.esbuild.version}"
      config :tailwind, path: "${pkgs.tailwindcss_4}/bin/tailwindcss", version: "${pkgs.tailwindcss_4.version}"
      ELIXIR
    '';
    postBuild = ''
      mix do deps.loadpaths --no-deps-check + assets.deploy
    '';
    postInstall = ''
      mkdir -p "$out/share/licenses/exnative-phoenix-reference"
      cp ${../LICENSE} "$out/share/licenses/exnative-phoenix-reference/LICENSE"
      ln -s ${dependencies} "$out/share/third-party-sources"
    '';
    meta.mainProgram = "exnative_phoenix";
  };
  beamCheck = pkgs.runCommandCC "exnative-phoenix-beam-check" {
    nativeBuildInputs = [
      elixir beam.hex beam.rebar3 pkgs.postgresql pkgs.procps
      pkgs.esbuild pkgs.tailwindcss_4 pkgs.curl
    ];
    ERL_FLAGS = "+S 2:2";
    ELIXIR_ERL_OPTIONS = "+fnu";
    MIX_REBAR3 = "${beam.rebar3}/bin/rebar3";
    EXN_TEST_ESBUILD_PATH = "${pkgs.esbuild}/bin/esbuild";
    EXN_TEST_ESBUILD_VERSION = pkgs.esbuild.version;
    EXN_TEST_TAILWIND_PATH = "${pkgs.tailwindcss_4}/bin/tailwindcss";
    EXN_TEST_TAILWIND_VERSION = pkgs.tailwindcss_4.version;
    EXN_PROGRESS_LIMIT = ../tests/progress-limit.sh;
    EXN_CLI_HELPERS = ../tests/cli-helpers.sh;
  } ''
    bash ${../tests/phoenix/beam.sh} ${source} ${dependencies} ${lexbor} "$out" \
      ${reference} ${../tests/phoenix/release-smoke.sh} ${../tests/phoenix/release-smoke.exs}
  '';
in
{
  inherit generator source dependencies reference beamCheck;
  inherit elixir;
  hex = beam.hex;
}
