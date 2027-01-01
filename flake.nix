{
  description = "ExNative compiler and qualification probes";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/2786a2a72088ecf32aea5b3ec52099e6a7cff78f";
    rust-overlay = {
      url = "github:oxalica/rust-overlay/ea2084066e0f3fed86a76a2654658ed2eb998046";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # The Rust port of CORE-MATH (docs/decisions/0014-correctly-rounded-math.md).
    core-math-rs = {
      url = "github:pmarreck/core_math_rs/65e949d8ae0eb1af2daa58a16686dded8e15ad89";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.rust-overlay.follows = "rust-overlay";
    };
  };

  outputs = { self, nixpkgs, rust-overlay, core-math-rs, ... }:
    let
      # The whole configuration, built with a given default runtime preference
      # for the compiler: "" keeps each safe/unsafe pair's measured default and
      # "safe" makes the compiler choose the safe side of every pair (see
      # runtime_alternatives.rs). Outputs are exposed for both below. With
      # contentAddressedPrograms, every program's generated Rust is a
      # content-addressed output (the measurement of early cutoff for every
      # program, docs/plan_context/suite-time.md); only the opt-in
      # legacyPackages caAll uses it.
      buildWith = { preference, contentAddressedPrograms ? false }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; };
      rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      darwin = import nixpkgs { system = "aarch64-darwin"; overlays = [ rust-overlay.overlays.default ]; };
      macosArm64Host = darwin.runCommand "exnative-macos-arm64-native-host" {
        allowSubstitutes = false;
      } ''
        test "$(uname -s)" = Darwin
        case "$(uname -m)" in arm64|aarch64) ;; *) exit 1 ;; esac
        uname -sm > "$out"
      '';
      macosSdkHost = darwin.runCommand "exnative-macos-sdk-native-prerequisites" {
        allowSubstitutes = false;
        allowedReferences = [ ];
      } ''
        mkdir "$out"
        uname -sm >"$out/platform.txt"
        /usr/bin/sw_vers -productVersion >"$out/product-version.txt"
        developer=$(/usr/bin/xcode-select -p 2>/dev/null || true)
        if [[ -n $developer && -x $developer/usr/bin/clang ]]; then
          /usr/bin/xcrun --sdk macosx --show-sdk-version >"$out/clt-sdk-version.txt"
          /usr/bin/xcrun --sdk macosx clang --version >"$out/clt-clang.txt"
        else
          printf 'system Apple command-line development tools unavailable\n' >"$out/clt-status.txt"
        fi
        policy='(version 1) (allow default) (deny file-read* (subpath "/nix/store"))'
        printf 'visible before confinement\n' > local-sentinel
        test -r ${./Cargo.toml}
        if /usr/bin/sandbox-exec -p "$policy" /bin/cat local-sentinel > /dev/null 2> isolation.err &&
          ! /usr/bin/sandbox-exec -p "$policy" /bin/cat ${./Cargo.toml} > /dev/null 2> denied.err &&
          grep -Fq 'Operation not permitted' denied.err; then
          printf 'native sandbox read control passed\n' >"$out/isolation.txt"
        else
          printf 'native nested sandbox check unavailable\n' >"$out/isolation.txt"
          sed -E 's@/nix/store/[^ ]+@<store-input>@g' isolation.err denied.err 2>/dev/null || true
        fi
      '';
      beam = pkgs.beam28Packages;
      otpRelease = pkgs.lib.versions.major beam.erlang.version;
      coreApplications = pkgs.runCommand "exnative-core-applications" {} ''
        bash ${./nix/core-applications.sh} ${beam.erlang.src} ${beam.elixir_1_20.src}
      '';
      coreOtpHeaders = pkgs.runCommand "exnative-core-otp-headers" {} ''
        bash ${./nix/core-otp-headers.sh} ${beam.erlang.src} ${./nix/xmerl-records.hrl}
      '';
      withMixLockBackport = package: package.overrideAttrs (previous: {
        patches = (previous.patches or [ ]) ++ [ ./nix/elixir-mix-lock-port-reuse.patch ];
      });
      elixir = withMixLockBackport beam.elixir_1_20;
      mathLibcExample = pkgs.runCommand "exnative-math-libc-example" {
        nativeBuildInputs = [ pkgs.binutils pkgs.gawk ];
      } ''
        bash ${./tests/math-libc/compare.sh} \
          ${elixir}/lib/elixir/bin/elixir ${beam.erlang} ${pkgs.pkgsMusl.beamMinimal28Packages.erlang} \
          ${./examples/math-libc.exs} ${./examples/math-libc-inputs.tsv} "$out" \
          ${elixir.version} ${beam.erlang.version}
      '';
      tools = [ rust elixir beam.erlang pkgs.jq pkgs.binutils ];
      # Counts the instructions a command retires (tests/count-work.c).
      countWork = pkgs.runCommandCC "exnative-count-work" { } ''
        mkdir -p "$out/bin"
        $CC -O2 -Wall -Wextra -Werror -o "$out/bin/count-work" ${./tests/count-work.c}
      '';
      # Runs a derivation's command outside the checks' run helper with
      # run's limits: 60 s without CPU and a backstop of at least ten times
      # the command's time, usage: ${progressLimit} IDLE BACKSTOP COMMAND...
      # (tests/progress-limit.sh). For commands whose timeout left them less
      # than ten times the time they take (docs/plan_context/work-budgets.md).
      progressLimit = "bash ${./tests/progress-limit.sh} ${./tests/cli-helpers.sh}";
      # The checks' shared helpers, with the instruction counter, the name of
      # one check derivation, its configuration (which column of its rows
      # holds its baselines: default, or safe where the compiler prefers the
      # safe side of every pair) and its rows of the work budget table beside
      # them (docs/plan_context/work-budgets.md). The rows are chosen while
      # the flake is evaluated, so that changing one check's rows rebuilds
      # only that check.
      #
      # A check that does the same work in both configurations stays one
      # derivation that both share (independentChecks), with helpers that
      # name the default configuration in both. independentCheck compares it
      # with its counterpart in the other configuration, so that one which
      # comes to depend on the preference fails evaluation instead of
      # measuring the safe side's work against the default column.
      inherit (let
        helpersIn = configuration: name: pkgs.runCommand "exnative-cli-helpers-${name}" {
          rows = pkgs.lib.concatMapStrings (row: row + "\n")
            (builtins.filter (pkgs.lib.hasPrefix "${name}\t")
              (pkgs.lib.splitString "\n" (builtins.readFile ./tests/work-budgets.tsv)));
          passAsFile = [ "rows" ];
        } ''
          mkdir "$out"
          cp ${./tests/cli-helpers.sh} "$out/cli-helpers.sh"
          cp "$rowsPath" "$out/work-budgets.tsv"
          cp ${countWork}/bin/count-work "$out/count-work"
          printf '%s\n' ${pkgs.lib.escapeShellArg name} > "$out/work-budget-name"
          printf '%s\n' ${configuration} > "$out/work-configuration"
        '';
        shared = builtins.mapAttrs (_: check: check (helpersIn "default")) independentChecks;
      in {
        cliHelpersFor = helpersIn ({ "" = "default"; safe = "safe"; }.${preference});
        independentCheckDerivations = shared;
        independentCheck = name:
          let
            other = (if preference == "" then safeConfiguration else defaultConfiguration)
              .independentCheckDerivations.${name};
          in
          # Content-addressed programs make every check that builds one differ
          # from both configurations; that configuration is measured, not run.
          if contentAddressedPrograms || shared.${name}.drvPath == other.drvPath then shared.${name}
          else throw "the ${name} check differs between the runtime preference configurations, so the two cannot share it: build it with cliHelpersFor";
      }) cliHelpersFor independentCheckDerivations independentCheck;
      # The checks that do the same work in both configurations, each given
      # the helpers for a check name.
      independentChecks = {
        m0 = helpersFor: pkgs.runCommand "exnative-m0" {
          inherit src;
          nativeBuildInputs = tools;
          allowedReferences = [ ];
        } ''
          bash "$src/tests/m0/run.sh" ${helpersFor "m0"}/cli-helpers.sh "$src" "$out" ${cargoVendor}
        '';
        erlangTranslation = helpersFor: pkgs.runCommand "exnative-erlang-translation-check" {
          nativeBuildInputs = [ elixir beam.erlang ];
        } ''
          bash ${./tests/erlang/check.sh} ${helpersFor "erlang-translation"}/cli-helpers.sh ${./tests/erlang} ${./frontend}
          touch "$out"
        '';
        stdlibDifferential = helpersFor: pkgs.runCommand "exnative-stdlib-differential-check" {
          nativeBuildInputs = [ elixir beam.erlang ];
        } ''
          test -s ${stdlibInventory}/public-functions.tsv
          bash ${./tests/stdlib/check.sh} ${helpersFor "stdlib-differential"}/cli-helpers.sh ${./tests/stdlib} ${vmLibraryTests} \
            ${beam.erlang.src}/lib/stdlib/test/lists_SUITE.erl
          touch "$out"
        '';
      };
      src = pkgs.lib.fileset.toSource {
        root = ./.;
        fileset = pkgs.lib.fileset.unions [
          ./frontend
          ./tests/m0
          ./examples/root-lifecycle.exs
          ./docs/ExNative-SPEC.md
          ./docs/compatibility.md
        ];
      };
      cargoVendor = pkgs.rustPlatform.importCargoLock {
        lockFile = ./tests/m0/dependency-control/Cargo.lock;
      };
      m0 = independentCheck "m0";
      target = "x86_64-unknown-linux-musl";
      muslRustFlags = [ "-Clinker=rust-lld" "-Clinker-flavor=ld.lld" "-Clink-self-contained=yes" ];
      allocatorSource = ./crates/exnative-cli/src/runtime/mimalloc.rs;
      builder = import ./nix/application.nix { inherit pkgs rust allocatorSource tlsLinks; };
      rustSpec = (builtins.fromTOML (builtins.readFile ./rust-toolchain.toml)).toolchain;
      rustWithSources = pkgs.rust-bin.fromRustupToolchain (
        rustSpec // { components = rustSpec.components ++ [ "rust-src" ]; }
      );
      smallSysroot = import ./nix/small-sysroot.nix { inherit pkgs rust rustWithSources target; };
      bigintVendor = pkgs.rustPlatform.importCargoLock {
        lockFile = ./crates/exnative-cli/src/runtime/Cargo.bigint.lock;
      };
      smallAllocatorVendor = pkgs.rustPlatform.importCargoLock {
        lockFile = ./crates/exnative-cli/src/runtime/Cargo.dlmalloc.lock;
      };
      graphemeVendor = pkgs.rustPlatform.importCargoLock {
        lockFile = ./crates/exnative-cli/src/runtime/Cargo.graphemes.lock;
      };
      mathVendor = pkgs.rustPlatform.importCargoLock {
        lockFile = ./crates/exnative-cli/src/runtime/Cargo.math.lock;
      };
      libcVendor = pkgs.rustPlatform.importCargoLock {
        lockFile = ./crates/exnative-cli/src/runtime/Cargo.libc.lock;
      };
      bigintGraphemeVendor = pkgs.symlinkJoin {
        name = "exnative-bigint-grapheme-vendor";
        paths = [ bigintVendor graphemeVendor ];
      };
      cRuntime = import ./nix/c-runtime.nix { inherit pkgs; erlang = beam.erlang; };
      jitRuntime = import ./nix/c-runtime.nix { inherit pkgs; erlang = beam.erlang; regexJit = true; };
      regexPcre2 = cRuntime.buildRegexPcre2 pkgs.pkgsMusl;
      dynamicRegexPcre2 = cRuntime.buildRegexPcre2 pkgs;
      # Keep the frontend's validation pin independent of OTP and of the
      # libraries linked into generated programs. Reuse the static, no-JIT build.
      frontendPcre2 = validatorFor dynamicRegexPcre2;
      validatorFor = runtime: runtime.overrideAttrs (_: previous: {
        version = "10.50";
        meta = previous.meta // { outputsToInstall = [ "out" "dev" ]; };
        src = pkgs.fetchFromGitHub {
          owner = "pmarreck";
          repo = "pcre2";
          rev = "1c0ad21a03f3a45e953424d90bed51fb4c6e00cb";
          hash = "sha256-qvwb4XTxEx9u1Q4FUIW/RzKeeopiNAJDQPyRoYfZKsU=";
        };
      });
      # The bytes of /E are directly observable. Isolate the runtime
      # serializer so its PCRE2 can never resolve the validator's calls.
      regexExporter = exporterFor pkgs dynamicRegexPcre2;
      exporterFor = libc: runtime: libc.runCommandCC "exnative-regex-exporter" {} ''
        "$CC" -O2 -std=c11 -Wall -Wextra -Werror -c ${./crates/exnative-expander/regex-export.c} \
          -I${pkgs.lib.getDev runtime}/include -o export.o
        "$LD" -r export.o ${runtime.out}/lib/libpcre2-8.a -o runtime.o
        "$OBJCOPY" --keep-global-symbol=exnative_regex_export \
          --keep-global-symbol=exnative_regex_export_free runtime.o isolated.o
        mkdir -p "$out/lib"
        "$AR" rcs "$out/lib/libexnative-regex-export.a" isolated.o
      '';
      floatShort = cRuntime.buildFloatShort pkgs.pkgsMusl;
      dynamicFloatShort = cRuntime.buildFloatShort pkgs;
      wasiPcre2 = wasiRuntime.out;
      wasiRuntime = cRuntime.buildRegexPcre2 pkgs.pkgsCross.wasi32;
      wasiExporter = import ./nix/prefixed-regex-export.nix {
        inherit pkgs;
        runtime = wasiRuntime;
        wrapper = ./crates/exnative-expander/regex-export.c;
      };
      wasiFloatShort = cRuntime.buildFloatShort pkgs.pkgsCross.wasi32;
      gnuLoader = "${pkgs.stdenv.cc.libc}/lib/ld-linux-x86-64.so.2";
      gnuLibraryPath = "${pkgs.stdenv.cc.libc}/lib:${pkgs.stdenv.cc.cc.lib}/lib";
      fastAllocator = pkgs.pkgsStatic.mimalloc.overrideAttrs (old: {
        cmakeFlags = (old.cmakeFlags or [ ]) ++ [ "-DMI_OVERRIDE=OFF" ];
      });
      appBuilder = pkgs.writeText "exnative-build.nix" ''
        { srcDir, release, bigint, graphemes ? false, regex ? false, regexJit ? false, floatText ? false, math ? false, actors ? false, network ? false, tls ? false, libcRuntime ? false, actorWorkers ? null, small ? false, smallAllocator ? false, fast ? false, dynamic ? false, wasi ? false, windows ? null, cArchivesJson ? "[]" }:
        let
          pkgs = import ${nixpkgs} { system = "${system}"; };
          cRuntime = import ${./nix/c-runtime.nix} { inherit pkgs regexJit; erlang = pkgs.beam28Packages.erlang; };
        in
        (import ${./nix/application.nix} {
          inherit pkgs;
          tlsLinks = dynamic: if dynamic then builtins.storePath "${tlsLinks true}"
            else builtins.storePath "${tlsLinks false}";
          rust = if windows != null then builtins.storePath "${windowsRust}"
            else if wasi then builtins.storePath "${crossRust}" else builtins.storePath "${rust}";
          allocatorSource = ${allocatorSource};
        }) {
          src = builtins.path { path = /. + srcDir; name = "exnative-generated"; };
          inherit release dynamic wasi windows actorWorkers tls;
          fastAllocator = if fast then builtins.storePath "${fastAllocator}" else null;
          smallAllocatorVendor = if smallAllocator then builtins.storePath "${smallAllocatorVendor}" else null;
          smallSysroot = if small then builtins.storePath "${smallSysroot}" else null;
          pcre2 = if !regex then null else if wasi then (cRuntime.buildRegexPcre2 pkgs.pkgsCross.wasi32).out
            else if dynamic then (cRuntime.buildRegexPcre2 pkgs).out
            else if regexJit then (cRuntime.buildRegexPcre2 pkgs.pkgsMusl).out
            else builtins.storePath "${regexPcre2.out}";
          ryu = if !floatText then null else if wasi then cRuntime.buildFloatShort pkgs.pkgsCross.wasi32
            else if dynamic then cRuntime.buildFloatShort pkgs
            else builtins.storePath "${floatShort}";
          actorVendor = if tls then builtins.storePath "${tlsVendor}"
            else if network then builtins.storePath "${networkVendor}"
            else if actors then builtins.storePath "${actorVendor}"
            else null;
          mathVendor = if math then builtins.storePath "${mathVendor}" else null;
          libcVendor = if libcRuntime && !network && !tls then builtins.storePath "${libcVendor}" else null;
          cArchives = map (archive: builtins.path {
            path = /. + archive;
            name = "exnative-foreign.a";
          }) (builtins.fromJSON cArchivesJson);
          cargoVendor =
            if bigint && graphemes then builtins.storePath "${bigintGraphemeVendor}"
            else if bigint then builtins.storePath "${bigintVendor}"
            else if graphemes then builtins.storePath "${graphemeVendor}"
            else null;
        }
      '';
      # Embed the owned sources, with their project-relative paths for
      # Code.require_file. Adding a library file includes it automatically.
      librarySources = let
        lib = pkgs.lib;
        files = lib.filter (p: lib.hasSuffix ".ex" (baseNameOf p))
          (lib.filesystem.listFilesRecursive ./frontend/stdlib);
        entry = path: let
          name = lib.removePrefix ((toString ./.) + "/") (toString path);
        in ''(${builtins.toJSON name}, include_str!("${path}")),'' + "\n";
      in pkgs.writeText "exnative-library-sources.rs"
        ("&[\n" + lib.concatMapStrings entry files + "]\n");
      # cargo fmt --all follows optional path dependencies even with their
      # features disabled. Keep every referenced Rust module available.
      compilerSources = sourcesFor false;
      sourcesFor = independent: pkgs.lib.fileset.toSource {
        root = ./.;
        fileset = pkgs.lib.fileset.unions ([
          ./Cargo.toml ./Cargo.lock ./frontend/native_helpers/list_to_string_argument.txt
          ./crates/exnative-cli ./crates/exnative-syntax
          ./crates/exnative-tls/Cargo.toml ./crates/exnative-tls/Cargo.lock
          ./crates/exnative-tls/src
          ./crates/exnative-eval ./crates/exnative-expander
        ] ++ (if independent then [
          ./frontend/kernel_conditionals.exs
          # The Rust helper registry selects the sources to embed. Keep every
          # implementation available without duplicating that registry in Nix.
          (pkgs.lib.fileset.fileFilter (file: file.hasExt "ex") ./frontend/native_helpers)
        ] else []));
      };
      compilerVendor = pkgs.rustPlatform.importCargoLock { lockFile = ./Cargo.lock; };
      # The license notices of every Cargo package the compiler is built
      # from, gathered from the same Cargo.lock so none is left out: the
      # crates each compiler links, with the build-time and other platforms'
      # crates beside them. Every package that ships a compiler carries them.
      # Left out, each with why: r-efi, a dependency of getrandom on UEFI
      # targets only, which no shipped compiler links and whose published
      # package carries no license file. Cargo's resolution for each
      # target a compiler ships for must not reach a package left out.
      compilerNoticesExcluded = [ "r-efi-5.3.0" ];
      compilerTargets = [
        "x86_64-unknown-linux-musl" "aarch64-unknown-linux-musl" "aarch64-apple-darwin"
        "x86_64-pc-windows-gnu" "aarch64-pc-windows-gnullvm" "wasm32-wasip1"
      ];
      compilerNotices = pkgs.runCommand "exnative-compiler-notices" {
        nativeBuildInputs = [ rust pkgs.jq ];
        allowedReferences = [ ];
        NOTICE_SCOPE = "License notices for the Cargo packages the ExNative compiler is built from";
      } ''
        excluded=" ${toString compilerNoticesExcluded} "
        export CARGO_HOME="$PWD/cargo-home"
        mkdir -p "$CARGO_HOME"
        printf '[source.crates-io]\nreplace-with = "vendored"\n[source.vendored]\ndirectory = "%s"\n' \
          ${compilerVendor} > "$CARGO_HOME/config.toml"
        for target in ${toString compilerTargets}; do
          cargo metadata --manifest-path ${compilerSources}/Cargo.toml --frozen --offline \
            --format-version 1 --filter-platform "$target" > metadata.json
          # The packages the compiler, exnative, reaches through dependencies
          # other than build and dev ones.
          jq -r '
            (.packages | map({key: .id, value: "\(.name)-\(.version)"}) | from_entries) as $names
            | (.resolve.nodes | map({key: .id, value: .}) | from_entries) as $nodes
            | [.packages[] | select(.name == "exnative") | .id
               | recurse($nodes[.].deps[] | select(any(.dep_kinds[]; .kind == null)) | .pkg)]
            | unique | map($names[.]) | .[]
          ' metadata.json > linked.txt
          grep -qx 'exnative-[0-9.]*' linked.txt || { echo "compiler notices: no exnative package for $target" >&2; exit 1; }
          for name in $excluded; do
            if grep -qxF "$name" linked.txt; then
              echo "compiler notices: the $target compiler links $name, which the notices leave out" >&2
              exit 1
            fi
          done
        done
        mkdir vendor
        for path in ${compilerVendor}/*; do
          name=''${path##*/}
          case $excluded in *" $name "*) continue ;; esac
          ln -s "$path" "vendor/$name"
        done
        for name in $excluded; do
          test -d "${compilerVendor}/$name" || { echo "compiler notices: $name is not in Cargo.lock" >&2; exit 1; }
        done
        install -Dm644 ${./LICENSE} "$out/exnative/LICENSE"
        bash ${./nix/application-notices.sh} "$out" compiler "$PWD/vendor"
        registry=$(grep -c '^source = "registry+' ${./Cargo.lock})
        gathered=$(jq '.cargo_packages | length' "$out/manifest.json")
        if [ "$registry" != "$((gathered + ${toString (builtins.length compilerNoticesExcluded)}))" ]; then
          echo "compiler notices: gathered $gathered packages and left out ${toString (builtins.length compilerNoticesExcluded)}, Cargo.lock holds $registry" >&2
          exit 1
        fi
      '';
      unicodeCaseData = pkgs.runCommand "exnative-unicode-tables" {
        nativeBuildInputs = [ rust ];
      } ''
        rustfmt --edition 2024 --check ${./nix/unicode-tables.rs}
        rustc --edition=2024 --crate-name unicode_tables -O -D warnings ${./nix/unicode-tables.rs} -o tables
        ./tables ${elixir.src}/lib/elixir/unicode ${beam.erlang.src}/lib/stdlib/uc_spec \
          ${elixirDerivedUnicodeProperties} "$out"
      '';
      # The VM-based generator belongs only to the differential check.
      unicodeCaseOracle = pkgs.runCommand "exnative-unicode-case-data" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
      } ''
        elixir ${./nix/unicode-case.exs} "$out"
        elixir ${./nix/unicode-normalization.exs} ${beam.erlang.src}/lib/stdlib/uc_spec "$out/normalization.rs"
        elixir ${./nix/grapheme-break-data.exs} ${beam.erlang.src}/lib/stdlib/uc_spec "$out/grapheme_break.rs"
        elixir ${./nix/atom-identifiers.exs} ${elixir.src}/lib/elixir/unicode "$out/atom_identifiers.rs"
      '';
      unicodeTables = pkgs.runCommand "exnative-unicode-tables-check" { } ''
        diff -ru ${unicodeCaseOracle} ${unicodeCaseData}
        # Positive control for the compiler's build dependency check.
        echo ${builtins.unsafeDiscardOutputDependency unicodeCaseOracle.drvPath} > roots
        bash ${./nix/derivation-closure.sh} roots > inputs
        grep -E '/[a-z0-9]{32}-elixir-[0-9].*\.drv$' inputs
        grep -E '/[a-z0-9]{32}-erlang-[0-9].*\.drv$' inputs
        touch "$out"
      '';
      # The sources of core_math_rs, the Rust translation of CORE-MATH, which
      # the compiler copies into the generated project of each program that
      # calls a transcendental :math function
      # (docs/decisions/0014-correctly-rounded-math.md). The compiler does
      # not carry them: the build environment names them (EXN_CORE_MATH_SOURCE
      # or an SDK's layout), so a new pin changes only what uses them.
      coreMathSourceWith = buildPkgs: buildPkgs.runCommand "exnative-core-math-source" { } ''
        mkdir "$out"
        cp -r --no-preserve=mode ${core-math-rs}/Cargo.toml ${core-math-rs}/LICENSE ${core-math-rs}/NOTICE ${core-math-rs}/src "$out/"
      '';
      coreMathSource = coreMathSourceWith pkgs;
      # The notice bundles read each package's notices from a vendor
      # directory.
      coreMathVendor = pkgs.linkFarm "exnative-core-math-vendor" [
        { name = "core_math_rs"; path = coreMathSource; }
      ];
      # The pinned port with its table of the atan2 inputs on which CORE-MATH
      # gives up bypassed, so try_atan2 reports RoundingUnproven on them again.
      # No known input reaches that error in the pinned port, and the math
      # check needs one to show that a program raises ArithmeticError there.
      # The table is still consulted (its answer is dropped), so the edit
      # leaves nothing unused, and the build fails if the line ever changes.
      coreMathUnproven = pkgs.runCommand "exnative-core-math-unproven" { } ''
        cp -r --no-preserve=mode ${coreMathSource} "$out"
        substituteInPlace "$out/src/atan2/mod.rs" --replace-fail \
          'known::correctly_rounded(y0, x0, Nearest::MODE)' \
          'known::correctly_rounded(y0, x0, Nearest::MODE).filter(|_| false)'
      '';
      elixirDerivedUnicodeProperties = pkgs.fetchurl {
        url = "https://www.unicode.org/Public/17.0.0/ucd/DerivedCoreProperties.txt";
        hash = "sha256-JMf+0RlcSC+q79XB5+uCHF7h+23gfs26pktWqZ2iLAg=";
      };
      unicodeCaseContextApp = applicationFor ./tests/stdlib/unicode_casing "unicode_case_contexts"
        "NativeUnicodeCaseContexts.main/0" null;
      unicodeCaseContextEvidence = compareReferenceWith { copy = copyCorpus; } "unicode-case-context" ''
        elixir ${./tests/stdlib/unicode_casing/unicode_case_context_oracle.exs} \
          ${elixirDerivedUnicodeProperties} ${elixir.src}/lib/elixir/unicode/UnicodeData.txt "$out" > "$out/result"
      '' ''
        mapfile -t inputs < "$out/inputs"
        env -i PATH=/unavailable ${unicodeCaseContextApp} "''${inputs[@]}" \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        report=${unicodeCaseContextApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.downcase/2"))' "$report"
        cp "$report" "$out/reachability.json"
      '';
      # These VM suites compile the source files themselves, including
      # intentionally mutated controls. Only their copy uses private names.
      vmLibraryTests = pkgs.runCommand "exnative-vm-library-tests" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        cp -R --no-preserve=mode ${./frontend} "$out"
        elixir -r "$out/stdlib.exs" -e '
          alias ExNative.Frontend.Stdlib
          for module <- Stdlib.provided() do
            File.write!(Stdlib.source(module), Stdlib.isolated_source(module))
          end
        '
      '';
      compiledFrontend = pkgs.runCommand "exnative-compiled-frontend" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        mkdir "$out"
        cp -R --no-preserve=mode ${./frontend}/. "$out"
        elixir ${./nix/compile-frontend.exs} "$out"
        elixir ${./nix/translate-otp.exs} "$out"
        elixir ${./nix/compile-stdlib.exs} "$out"
      '';
      # A derivation that emits a program's Rust. A program names the
      # frontend's own files relative to it, so its Rust must not refer to
      # the packaged frontend: if it did, it would change with every change
      # to the frontend, even with the same Rust otherwise, and would name
      # where the compiler is installed.
      generatedRust = name: attributes: pkgs.runCommand "exnative-generated-${name}"
        (attributes // { disallowedReferences = [ compiledFrontend ]; });
      independentGeneratedRust = name: attributes: pkgs.runCommand "exnative-generated-${name}"
        (attributes // { disallowedReferences = [ independentCompiler ]; });
      # labeled = false builds the same compiler without the rN-abcdef
      # revision, which changes with every commit, so that what depends on
      # it is rebuilt only when the compiler's sources change.
      compilerFor = {
        triple, platform, toolchain, portable ? false, runner ? null,
        buildPkgs ? pkgs, rustflags ? muslRustFlags, variant ? "musl",
        labeled ? true, independent, entryChecks ? false,
      }:
      assert !entryChecks || (independent && !labeled && !portable);
      let
        features = if entryChecks then "--features entry-checks"
          else pkgs.lib.optionalString independent "--features independent";
        targetEnv = buildPkgs.lib.toUpper (builtins.replaceStrings [ "-" ] [ "_" ] triple);
        suffix = buildPkgs.lib.optionalString (triple == "wasm32-wasip1") ".wasm";
      in buildPkgs.stdenv.mkDerivation ({
        pname = "exnative";
        version = "0.1.0";
        src = sourcesFor independent;
        strictDeps = true;
        nativeBuildInputs = [ toolchain ] ++ buildPkgs.lib.optional buildPkgs.stdenv.hostPlatform.isDarwin buildPkgs.cctools;
        EXN_FRONTEND = if portable || independent then null else compiledFrontend;
        EXN_ELIXIR = if portable || independent then null else "${elixir}/bin/elixir";
        EXN_UNICODE_CASE_DATA = unicodeCaseData;
        EXN_LIBRARY_SOURCES = if independent then librarySources else null;
        # Only the packaged compiler names the core_math_rs sources: it
        # changes with every commit anyway. The compiler the checks use
        # leaves them out, so that a new pin rebuilds only the checks that
        # build programs calling a transcendental function, which name them
        # themselves.
        EXN_CORE_MATH_SOURCE = if labeled && !portable then coreMathSource else null;
        EXN_ERLANG_BIN = if portable || independent then null else "${beam.erlang}/bin";
        EXN_OTP_RELEASE = otpRelease;
        EXN_CORE_APPLICATIONS = coreApplications;
        EXN_OTP_HEADERS = coreOtpHeaders;
        EXN_APP_BUILDER = if portable then null else appBuilder;
        EXN_OTP_RYU = if portable then null else "${floatShort}/lib/libexnative_float_short.a";
        EXN_BUILD_TARGET = triple;
      } // buildPkgs.lib.optionalAttrs (preference != "") {
        EXN_DEFAULT_PREFERENCE = preference;
      } // {
        EXN_BUILD_PLATFORM = platform;
        EXN_BUILD_VARIANT = variant;
        allowedReferences = if portable then [ ] else null;
        EXN_BUILD_REVISION =
          if labeled && self ? revCount && self ? shortRev
          then "r${toString self.revCount}-${builtins.substring 0 6 self.shortRev}"
          else "revision unavailable";
        configurePhase = ''
          export CARGO_HOME="$TMPDIR/cargo"
          mkdir -p "$CARGO_HOME"
          cat > "$CARGO_HOME/config.toml" <<'EOF'
          [source.crates-io]
          replace-with = "vendored"
          [source.vendored]
          directory = "${compilerVendor}"
          EOF
          export CARGO_TARGET_${targetEnv}_RUSTFLAGS="${buildPkgs.lib.concatStringsSep " " rustflags}${buildPkgs.lib.optionalString portable " --remap-path-prefix=${compilerVendor}=/exnative-compiler-vendor"}"
        '';
        buildPhase = ''
          cargo build --frozen --release --target ${triple} ${features}
        '';
        doCheck = true;
        checkPhase = ''
          # Atom types are tested with Type::is_atom, never by comparison with
          # Type::ATOM: a set of atom names is an atom type too
          # (docs/plan_context/singleton-atoms.md).
          if grep -rn -E '([!=]=[[:space:]]*Type::ATOM|Type::ATOM[[:space:]]*[!=]=|&Type::ATOM\)|Some\(Type::ATOM\)[[:space:]]*[!=]=|[!=]=[[:space:]]*Some\(&?Type::ATOM\))' crates/exnative-cli/src; then
            echo "compare atom types with Type::is_atom, not with Type::ATOM" >&2
            exit 1
          fi
          # Code generation may compare Rust layouts, never analysis keys.
          if grep -rnE '\b(TypeKey|canonical_key)\b' crates/exnative-cli/src/emit.rs crates/exnative-cli/src/emit; then
            echo "use Shapes::repr for Rust storage decisions" >&2
            exit 1
          fi
          # Keep scalar predicates separate from type identity. Reject
          # equality, optional values, slices and membership comparisons.
          scalar='Type::(Integer|Float|Binary|BinaryList|Bitstring)\b'
          scalarTest="([!=]=[[:space:]]*(&?\\[|Some\\(&?)?$scalar|$scalar[[:space:]]*[!=]=|contains\\(&$scalar\\))"
          if grep -rn -E "$scalarTest" crates/exnative-cli/src; then
            echo "use the corresponding Type predicate for scalar tests" >&2
            exit 1
          fi
          cargo fmt --all --check
          # Clippy warnings fail the build (docs/plan_context/rust-linting.md).
          cargo clippy --frozen --all-targets --target ${triple} ${features} -- -D warnings
          ${pkgs.lib.optionalString (runner != null) ''
            export CARGO_TARGET_${targetEnv}_RUNNER="${runner}${pkgs.lib.optionalString (triple == "wasm32-wasip1") " --dir=$TMPDIR::/tmp --env EXN_TEST_TMPDIR=/tmp"}"
          ''}
          cargo test --frozen --target ${triple} ${features}
        '';
        installPhase = ''
          install -Dm755 target/${triple}/release/exnative${suffix} "$out/bin/exn${suffix}"
          ln -s exn${suffix} "$out/bin/exnative${suffix}"
        '';
      } // buildPkgs.lib.optionalAttrs buildPkgs.stdenv.hostPlatform.isDarwin {
        postFixup = ''
          otool -L "$out/bin/exn"
          otool -l "$out/bin/exn" | awk '/cmd LC_RPATH/{show=1} show && /path /{print; show=0}'
          /usr/bin/codesign --force --sign - "$out/bin/exn"
          /usr/bin/codesign --verify --strict "$out/bin/exn"
        '';
      });
      # Keep the earlier Mix compiler for explicit comparisons. Check
      # inputs omit the revision so a new commit alone does not rebuild
      # every program.
      mixCompilerFor = labeled: compilerFor {
        inherit labeled;
        triple = target;
        platform = "linux-amd64";
        toolchain = rust;
        independent = false;
      };
      mixCompiler = mixCompilerFor false;
      independentCompilerFor = labeled: compilerFor {
        # Limit the multi-entry test driver to the internal test compiler.
        entryChecks = !labeled;
        inherit labeled;
        triple = "x86_64-unknown-linux-gnu";
        platform = "linux-amd64";
        variant = "gnu";
        toolchain = rust;
        independent = true;
        rustflags = [ "-Lnative=${frontendPcre2.out}/lib" "-Lnative=${regexExporter}/lib" ];
      };
      independentCompiler = independentCompilerFor false;
      independentClosure = pkgs.closureInfo { rootPaths = [ independentCompiler ]; };
      independentVendor = pkgs.symlinkJoin {
        name = "exnative-independent-vendor";
        paths = [ actorBigintVendor mathVendor graphemeVendor libcVendor ];
      };
      independentFixtures = pkgs.lib.fileset.toSource {
        root = ./tests;
        fileset = pkgs.lib.fileset.unions [
          (pkgs.lib.fileset.fileFilter (file: file.hasExt "ex" || file.hasExt "exs") ./tests/m0)
          ./tests/m0/independent-characters.sh
          ./tests/m1/cross-target.ex
          ./tests/stdlib/native/process_hibernate.ex
          ./tests/m1/fixtures
          ./tests/m1/macos-sdk-runtime.ex
          ./tests/m1/sdk-arm64-macro.ex
          ./tests/m1/sdk-macro.ex
          ./tests/m2/values/contracts.ex
          ./tests/m2/values/deep-maps.ex
          ./tests/m2/values/equality.ex
          ./tests/m2/values/map-aliasing.ex
          ./tests/m2/values/maps.ex
          ./tests/m2/values/structs.ex
          ./tests/m3/bindings.ex
          ./tests/m3/direct-arity.ex
          ./tests/m3/lists.ex
          ./tests/m3/nil-arithmetic.ex
          ./tests/m3/with.ex
          ./tests/m3/float-multiply-blame.ex
          ./tests/m5/bit-bindings.ex
          ./tests/m5/chardata.ex
          ./tests/m5/regex.ex
          ./tests/m6/filters.ex
          ./tests/m8/pid.ex
          ./tests/m8/selective.ex
          ./tests/m8/wait.ex
          ./tests/m9/tuple-size.ex
          ./tests/m10/strategies.ex
        ];
      };
      # Keep the application outputs in the closure audit as well as their
      # generated Rust sources. Fixture directories do not select a compiler.
      independentPrerequisites = let
        withOptions = mode: fixture: entry: options:
          applicationTargetWith mode ./tests/stdlib/prerequisites fixture entry
            options;
        native = fixture: entry: cargoVendor:
          withOptions "native" fixture entry { inherit cargoVendor; };
      in {
        pureActorExceptionApp = withOptions "actor" "pure_actor_exception"
          "NativePureActorExceptionContract.main/0" { actorVendor = actorBigintVendor; };
        functionMfaApp = native "function_mfa"
          "NativeFunMfaContract.main/0" null;
        erlangAtomErrorApp = native "erlang_atom_error"
          "NativeErlangAtomErrorContract.main/0" bigintVendor;
        erlangAtomErrorActor = withOptions "actor" "erlang_atom_error"
          "NativeErlangAtomErrorContract.actor/0" { actorVendor = actorBigintVendor; };
        erlangMatchErrorApp = native "erlang_match_error"
          "NativeErlangMatchErrorContract.main/0" bigintVendor;
        erlangMatchErrorActor = withOptions "actor" "erlang_match_error"
          "NativeErlangMatchErrorContract.actor/0" { actorVendor = actorBigintVendor; };
        processDictionarySnapshotApp = withOptions "native" "process_dictionary_snapshot"
          "NativeProcessDictionarySnapshotContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        processDictionarySnapshotActor = withOptions "actor" "process_dictionary_snapshot"
          "NativeProcessDictionarySnapshotContract.actor/0" { actorVendor = actorBigintVendor; ryu = floatShort; };
        calendarUnixApp = native "calendar_unix"
          "NativeCalendarUnixContract.main/0" bigintVendor;
        systemTimeNormalizationApp = native "system_time_normalization"
          "NativeSystemTimeNormalizationContract.main/0" bigintVendor;
        calendarConfigurationApp = native "calendar_configuration"
          "NativeCalendarConfigurationContract.main/0" null;
        configuredDateTimeApp = native "datetime_configured_provider"
          "NativeConfiguredDateTimeContract.main/0" bigintVendor;
        calendarISODaysApp = native "calendar_iso_days"
          "NativeCalendarISODaysContract.main/0" bigintVendor;
        dateTimeUnixApp = native "datetime_unix"
          "NativeDateTimeUnixContract.main/0" bigintVendor;
        dateTimeShiftZoneApp = native "datetime_shift_zone"
          "NativeDateTimeShiftZoneContract.main/0" bigintVendor;
        dateGregorianOperationsApp = native "date_gregorian_operations"
          "NativeDateGregorianContract.main/0" bigintVendor;
        calendarISOTextApp = native "calendar_iso_text"
          "NativeCalendarISOTextContract.main/0" bigintVendor;
        dateTimeISOTextApp = native "datetime_iso_text"
          "NativeDateTimeISOTextContract.main/0" bigintVendor;
        dateTimeISOOutputApp = native "datetime_iso_output"
          "NativeDateTimeISOOutputContract.main/0" bigintVendor;
        calendarISOIodataApp = native "calendar_iso_iodata"
          "NativeCalendarISOIodataContract.main/0" bigintVendor;
        gregorianEpochApp = native "gregorian_epoch_conversions"
          "NativeGregorianEpochContract.main/0" bigintVendor;
        calendarErlangTuplesApp = native "calendar_erlang_tuples"
          "NativeCalendarErlangTuplesContract.main/0" bigintVendor;
        naiveErlangTuplesApp = native "naive_erlang_tuples"
          "NativeNaiveErlangTuplesContract.main/0" bigintVendor;
        calendarUTCProjectionsApp = native "calendar_utc_projections"
          "NativeCalendarUTCProjectionsContract.main/0" bigintVendor;
        calendarISOShiftsApp = native "calendar_iso_shifts"
          "NativeCalendarISOShiftsContract.main/0" bigintVendor;
        calendarDurationParsingApp = native "calendar_duration_parsing"
          "NativeCalendarDurationParsingContract.main/0" bigintVendor;
        calendarDatePartsApp = native "calendar_date_parts"
          "NativeCalendarDatePartsContract.main/0" bigintVendor;
        calendarDayBoundariesApp = native "calendar_day_boundaries"
          "NativeCalendarDayBoundariesContract.main/0" bigintVendor;
        naiveTimeComparisonApp = native "naive_time_comparison"
          "NativeNaiveTimeComparisonContract.main/0" bigintVendor;
        timeFractionOperationsApp = native "time_fraction_operations"
          "NativeTimeFractionOperationsContract.main/0" bigintVendor;
        dateTimeAddFormatApp = native "datetime_add_format"
          "NativeDateTimeAddFormatContract.main/0" bigintVendor;
        naiveTimeAddApp = native "naive_time_add"
          "NativeNaiveTimeAddContract.main/0" bigintVendor;
        calendarFixedUnitsApp = native "calendar_fixed_units"
          "NativeCalendarFixedUnitsContract.main/0" bigintVendor;
        dateTimeComparisonApp = native "datetime_comparison"
          "NativeDateTimeComparisonContract.main/0" bigintVendor;
        dateTimeNowApp = native "datetime_now"
          "NativeDateTimeNowContract.main/0" bigintVendor;
        dateTimeUtcNowApp = native "datetime_utc_now"
          "NativeDateTimeUtcNowContract.main/0" bigintVendor;
        fileInfoApp = native "file_info"
          "NativeFileInfoContract.main/0" bigintVendor;
        localCalendarApp = withOptions "native" "local_calendar"
          "NativeLocalCalendarContract.main/0" { cargoVendor = bigintVendor; inherit libcVendor; };
        calendarStrftimeApp = native "calendar_strftime"
          "NativeCalendarStrftimeContract.main/0" bigintGraphemeVendor;
        processIOStreamApp = withOptions "actor" "process_io_stream"
          "NativeProcessIOStreamContract.main/0" { actorVendor = actorBigintVendor; };
        filenameApp = native "filename"
          "NativeFilenameContract.main/0" bigintVendor;
        filenameJoinOnlyApp = native "filename"
          "NativeFilenameContract.join_only/0" bigintVendor;
        fileErrorsApp = native "file_errors"
          "NativeFileErrorsContract.main/0" bigintVendor;
        cwdErrorApp = native "file_errors"
          "NativeFileErrorsContract.cwd_error/0" bigintVendor;
        listDirectoryApp = native "list_directory"
          "NativeListDirectoryContract.main/0" bigintVendor;
        filesystemMutationApp = native "filesystem_mutation"
          "NativeFilesystemMutationContract.main/0" bigintVendor;
        bareFileMutationApp = native "filesystem_mutation"
          "NativeFilesystemMutationContract.bare/0" bigintVendor;
        fileLinksApp = native "file_links"
          "NativeFileLinksContract.main/0" bigintVendor;
        bareCreateLinkApp = native "file_links"
          "NativeFileLinksContract.bare/0" bigintVendor;
        changeDirectoryApp = native "change_directory"
          "NativeChangeDirectoryContract.main/0" bigintVendor;
        pathWildcardApp = native "path_wildcard"
          "NativePathWildcardContract.main/0" bigintVendor;
        actorPathWildcardApp = withOptions "actor" "path_wildcard"
          "NativePathWildcardContract.main/0" { actorVendor = actorBigintVendor; };
        barePathWildcardApp = native "path_wildcard"
          "NativePathWildcardContract.bare/0" bigintVendor;
        nulPathWildcardApp = native "path_wildcard"
          "NativePathWildcardContract.nul/0" bigintVendor;
        fileTypeApp = native "file_type"
          "NativeFileTypeContract.main/0" bigintVendor;
        copyFileApp = native "copy_file"
          "NativeCopyFileContract.main/0" bigintVendor;
        bareCopyFileApp = native "copy_file"
          "NativeCopyFileContract.bare/0" bigintVendor;
        renameFileApp = native "rename_file"
          "NativeRenameFileContract.main/0" bigintVendor;
        bareRenameFileApp = native "rename_file"
          "NativeRenameFileContract.bare/0" bigintVendor;
        safeRelativePathApp = native "safe_relative_path"
          "NativeSafeRelativePathContract.main/0" bigintVendor;
        actorSafeRelativePathApp = withOptions "actor" "safe_relative_path"
          "NativeSafeRelativePathContract.main/0" { actorVendor = actorBigintVendor; };
        bareSafeRelativePathApp = native "safe_relative_path"
          "NativeSafeRelativePathContract.bare/0" null;
        bareFileInfoApp = native "file_info"
          "NativeFileInfoContract.bare/0" bigintVendor;
        systemHomeApp = native "system_home"
          "NativeSystemHomeContract.main/0" bigintVendor;
        requiredHomeApp = native "system_home"
          "NativeSystemHomeContract.required/0" bigintVendor;
        readFileApp = native "read_file"
          "NativeReadFileContract.main/0" bigintVendor;
        writeFileApp = native "write_file"
          "NativeWriteFileContract.main/0" bigintVendor;
        bareWriteFileApp = native "write_file"
          "NativeWriteFileContract.bare/0" bigintVendor;
        osEnvironmentApp = native "os_environment"
          "NativeOsEnvironmentContract.main/0" bigintVendor;
        workingDirectoryApp = native "working_directory"
          "NativeWorkingDirectoryContract.main/0" bigintVendor;
        workingDirectoryOnlyApp = native "working_directory"
          "NativeWorkingDirectoryContract.cwd_only/0" bigintVendor;
        findExecutableApp = native "find_executable"
          "NativeFindExecutableContract.main/0" bigintVendor;
        pathAbsnameApp = native "path_absname"
          "NativePathAbsnameContract.main/0" bigintVendor;
        barePathAbsnameApp = native "path_absname_only"
          "NativePathAbsnameOnly.main/0" null;
        pathLexicalApp = native "path_lexical"
          "NativePathLexicalContract.main/0" bigintVendor;
        pathLexicalHomeApp = native "path_lexical"
          "NativePathLexicalContract.home/0" bigintVendor;
        barePathExpandApp = native "path_expand_only"
          "NativePathExpandOnly.main/0" bigintVendor;
        pathMissingCwdApp = native "path_missing_cwd"
          "NativePathMissingCwd.main/0" bigintVendor;
        pathChardataApp = native "path_chardata"
          "NativePathChardataContract.main/0" bigintVendor;
        barePathChardataApp = native "path_chardata"
          "NativePathChardataContract.bare/0" null;
        pathArgumentApp = native "path_argument_reasons"
          "NativePathArgumentReasons.main/0" bigintVendor;
        barePathArgumentApp = native "path_argument_reasons"
          "NativePathArgumentReasons.bare/0" null;
        unicodeNormalizationApp = native "unicode_binary"
          "ErlangUnicodeNormalizationContract.main/0" bigintVendor;
        stringUnicodeApp = withOptions "native" "string_unicode"
          "NativeStringUnicodeContract.main/0" {
            cargoVendor = bigintGraphemeVendor;
            pcre2 = regexPcre2.out;
          };
        malformedGraphemeApp = native "malformed_grapheme"
          "NativeMalformedGraphemeContract.main/0" bigintGraphemeVendor;
        bareMalformedGraphemeApp = native "malformed_grapheme"
          "NativeMalformedGraphemeContract.bare/0" bigintGraphemeVendor;
        jaroSimilarityApp = withOptions "native" "jaro_similarity"
          "NativeJaroSimilarityContract.main/0" { cargoVendor = bigintGraphemeVendor; ryu = floatShort; };
        bareJaroSimilarityApp = native "jaro_similarity"
          "NativeJaroSimilarityContract.bare/0" bigintGraphemeVendor;
        unicodeCodepointApp = native "unicode_codepoint"
          "NativeUnicodeCodepointContract.main/0" bigintVendor;
        bareUnicodeCodepointApp = native "unicode_codepoint"
          "NativeUnicodeCodepointContract.bare/0" bigintVendor;
        unicodeFlatCodepointApp = native "unicode_flat_codepoint"
          "NativeUnicodeFlatCodepointContract.main/0" bigintVendor;
        bareUnicodeFlatCodepointApp = native "unicode_flat_codepoint"
          "NativeUnicodeFlatCodepointContract.bare/0" bigintVendor;
        unicodeImproperCodepointApp = native "unicode_improper_codepoint"
          "NativeUnicodeImproperCodepointContract.main/0" bigintVendor;
        unicodeGraphemeApp = native "unicode_grapheme"
          "NativeUnicodeGraphemeContract.main/0" bigintVendor;
        bareUnicodeGraphemeApp = native "unicode_grapheme"
          "NativeUnicodeGraphemeContract.bare/0" bigintVendor;
        unicodeCharlistGraphemeApp = native "unicode_charlist_grapheme"
          "NativeUnicodeCharlistGraphemeContract.main/0" bigintVendor;
        unicodeTitlecaseApp = native "unicode_titlecase"
          "NativeUnicodeTitlecaseContract.main/0" bigintVendor;
        bareUnicodeTitlecaseApp = native "unicode_titlecase"
          "NativeUnicodeTitlecaseContract.bare/0" bigintVendor;
        stringRegexIntegerApp = withOptions "native" "string_regex_integer"
          "NativeStringRegexIntegerContract.main/0" { cargoVendor = bigintVendor; pcre2 = regexPcre2.out; };
        stringCaseModesApp = native "string_case_modes"
          "NativeStringCaseModesContract.main/0" bigintGraphemeVendor;
        regexPatternInspectionApp = withOptions "native" "regex_pattern_inspection"
          "NativeRegexPatternInspectionContract.main/0" { pcre2 = regexPcre2.out; };
        stringWhitespaceApp = native "string_whitespace"
          "NativeStringWhitespaceContract.main/0" bigintVendor;
        stringCapitalizeApp = native "string_capitalize"
          "NativeStringCapitalizeContract.main/0" bigintVendor;
        bareStringCapitalizeApp = native "string_capitalize"
          "NativeStringCapitalizeContract.bare/0" bigintVendor;
        stringEdgesApp = native "string_edges"
          "NativeStringEdgesContract.main/0" bigintVendor;
        stringEdgesBare = native "string_edges"
          "NativeStringEdgesContract.bare/0" bigintVendor;
        stringPaddingApp = native "string_padding"
          "NativeStringPaddingContract.main/0" bigintGraphemeVendor;
        nestedCodepointApp = native "unicode_nested_codepoint"
          "NativeNestedCodepointContract.main/0" bigintVendor;
        nestedGraphemeApp = native "unicode_nested_grapheme"
          "NativeNestedGraphemeContract.main/0" bigintVendor;
        nestedGraphemeBare = native "unicode_nested_grapheme"
          "NativeNestedGraphemeContract.bare/0" null;
        erlangStringLengthApp = native "erlang_string_length"
          "NativeErlangStringLengthContract.main/0" bigintVendor;
        erlangStringLengthBare = native "erlang_string_length"
          "NativeErlangStringLengthContract.bare/0" null;
        improperGraphemeApp = native "unicode_improper_grapheme"
          "NativeImproperGraphemeContract.main/0" bigintVendor;
        bareImproperLength = native "unicode_improper_grapheme"
          "NativeImproperGraphemeContract.bare_length/0" null;
        bareImproperGrapheme = native "unicode_improper_grapheme"
          "NativeImproperGraphemeContract.bare_grapheme/0" null;
        bareImproperCodepoint = native "unicode_improper_grapheme"
          "NativeImproperGraphemeContract.bare_codepoint/0" null;
        stringCharacterTraitsApp = native "string_character_traits"
          "NativeStringCharacterTraitsContract.main/0" bigintVendor;
        stringBagDistanceApp = native "string_bag_distance"
          "NativeStringBagDistanceContract.main/0" bigintGraphemeVendor;
        unicodeRescueApp = native "unicode_rescue"
          "NativeUnicodeRescueContract.main/0" bigintVendor;
        bareUnicodeRescueApp = native "unicode_rescue"
          "NativeUnicodeRescueContract.bare/0" null;
        stringNormalizeOnly = native "string_unicode"
          "NativeStringUnicodeContract.normalize_only/0" null;
        stringRangeSliceApp = native "string_range_slice"
          "NativeStringRangeSliceContract.main/0" bigintGraphemeVendor;
        stringLegacySliceApp = native "string_range_slice"
          "NativeStringRangeSliceContract.legacy/0" bigintGraphemeVendor;
        stringSplitOptionsApp = native "string_split_options"
          "NativeStringSplitOptionsContract.main/0" bigintGraphemeVendor;
        stringSplitterApp = native "string_splitter"
          "NativeStringSplitterContract.main/0" bigintGraphemeVendor;
        stringSplitterSelected = native "string_splitter"
          "NativeStringSplitterContract.selected_pattern/0" bigintGraphemeVendor;
        unicodeImproperApp = native "unicode_improper"
          "UnicodeImproperContract.main/0" bigintVendor;
        unicodeStringBare = native "unicode_improper"
          "UnicodeImproperContract.string_bare/0" null;
        mapIteratorApp = withOptions "native" "map_iterator"
          "NativeMapIteratorContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        mapLookupActor = withOptions "actor" "map_iterator"
          "NativeMapIteratorContract.actor_required/0" { actorVendor = actorBigintVendor; ryu = floatShort; };
        posixTimeApp = native "posix_time"
          "NativePosixTimeContract.main/0" bigintVendor;
        barePosixTimeApp = native "posix_time"
          "NativePosixTimeContract.bare/0" bigintVendor;
        actorTimeNormalizationApp = withOptions "actor" "system_time_normalization"
          "NativeSystemTimeNormalizationContract.actors/0" { actorVendor = actorBigintVendor; };
        erlangTimeOffsetApp = native "time_offset"
          "NativeTimeOffsetContract.main/0" bigintVendor;
        erlangClockArgumentsApp = withOptions "native" "clock_arguments"
          "NativeClockArgumentContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        calendarCompatibilityApp = native "calendar_compatibility"
          "NativeCalendarCompatibilityContract.main/0" null;
        missingCalendarRolloverApp = native "calendar_compatibility"
          "NativeCalendarCompatibilityContract.missing_rollover/0" null;
        actorExceptionMessageApp = withOptions "actor" "actor_exception_message_failure" "NativeActorExceptionMessageFailure.main/0"
          { actorVendor = actorBigintVendor; };
        actorUndefinedRescueApp = withOptions "actor" "actor_undefined_rescue"
          "NativeActorUndefinedRescueContract.main/0" { actorVendor = actorBigintVendor; };
        ioWriteApp = withOptions "native" "io_write"
          "NativeIoWriteContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        bareIoWriteApp = native "io_write"
          "NativeIoWriteContract.bare/0" bigintVendor;
        actorIoWriteApp = withOptions "actor" "process_io_output"
          "NativeProcessIOOutputContract.main/0" { actorVendor = actorBigintVendor; };
        binaryDeviceApp = native "binary_device"
          "NativeBinaryDeviceContract.main/0" bigintVendor;
        binaryDeviceBare = native "binary_device"
          "NativeBinaryDeviceContract.bare/0" null;
        processBinaryOutputApp = withOptions "actor" "process_binary_output"
          "NativeProcessBinaryOutputContract.main/0" { actorVendor = actorBigintVendor; };
        runtimeCodeApp = native "runtime_code"
          "RuntimeCodeFixture.build_time/0" null;
        binaryReplaceApp = withOptions "native" "binary_replace"
          "BinaryReplaceContract.main/0" { pcre2 = regexPcre2.out; cargoVendor = bigintGraphemeVendor; };
        binaryReplaceDeprecatedApp = native "binary_replace"
          "BinaryReplaceContract.deprecated_option/0" bigintGraphemeVendor;
        binaryAtomApp = native "binary_atoms"
          "BinaryAtomContract.main/0" bigintVendor;
        binaryAtomBare = native "binary_atoms"
          "BinaryAtomContract.bare/0" null;
        binaryAtomActor = withOptions "actor" "binary_atoms"
          "BinaryAtomContract.actor/0" { actorVendor = actorBigintVendor; };
        strictFloatApp = native "float_conversions"
          "FloatConversionContract.main/0" bigintVendor;
        strictFloatBare = native "float_conversions"
          "FloatConversionContract.bare/0" null;
        strictFloatListBare = native "float_conversions"
          "FloatConversionContract.list_bare/0" null;
        erlangBinaryToListApp = native "erlang_binary_to_list"
          "NativeErlangBinaryToListContract.main/0" bigintVendor;
        compiledBinaryPatternApp = native "compiled_binary_pattern"
          "ErlangCompiledBinaryPatternContract.main/0" bigintVendor;
        binaryStringApp = native "binary_string" "ErlangBinaryStringPrerequisite.native/0" bigintVendor;
        rawFileApp = native "raw_file_handle"
          "NativeRawFileHandleContract.main/0" null;
        rawFileActor = withOptions "actor" "raw_file_handle"
          "NativeRawFileHandleContract.actor/0" { inherit actorVendor; };
        cookedFileActor = withOptions "actor" "cooked_file_device"
          "NativeCookedFileProtocolOracle.main/0" { actorVendor = actorBigintVendor; };
        cookedFileIoBeforeOpenActor = withOptions "actor" "cooked_file_device"
          "NativeCookedFileProtocolOracle.io_before_open/0" { actorVendor = actorBigintVendor; };
        dynamicFileModesApp = withOptions "actor" "dynamic_file_modes"
          "NativeDynamicFileModes.main/0" { actorVendor = actorBigintVendor; };
        rawFileAliasApp = withOptions "actor" "raw_file_alias"
          "RawFileAliasControl.main/0" { actorVendor = actorBigintVendor; };
        fileDescriptorNative = withOptions "native" "file_descriptor_inspection"
          "FileDescriptorInspection.main/0" { };
        fileDescriptorActor = withOptions "actor" "file_descriptor_inspection"
          "FileDescriptorInspection.main/0" { actorVendor = actorBigintVendor; };
        publicFileOpenApp = withOptions "actor" "public_file_open"
          "PublicFileOpenContract.main/0" { actorVendor = actorBigintVendor; };
        stringUtf8App = native "string_utf8"
          "NativeStringUtf8Contract.main/0" bigintVendor;
        stringUtf8CorpusApp = native "string_utf8_corpus"
          "NativeStringUtf8Corpus.main/0" bigintVendor;
        stringByteSliceApp = native "string_byte_slice"
          "NativeStringByteSliceContract.main/0" bigintVendor;
        stringByteSliceBare = native "string_byte_slice"
          "NativeStringByteSliceContract.bare/0" null;
        standardInputApp = native "standard_input"
          "NativeStandardInputContract.main/0" bigintVendor;
        malformedInputApp = native "standard_input"
          "NativeStandardInputContract.malformed/0" bigintVendor;
        inputBufferBoundaryApp = native "standard_input"
          "NativeStandardInputContract.buffer_boundary/0" bigintVendor;
        publicReadsApp = native "standard_input"
          "NativeStandardInputContract.public_reads/0" bigintVendor;
        actorInputApp = withOptions "actor" "standard_input"
          "NativeStandardInputContract.actors/0" { actorVendor = actorBigintVendor; };
        processIOInputApp = withOptions "actor" "process_io_input"
          "NativeProcessIOInputContract.main/0" { actorVendor = actorBigintVendor; };
        processIOReadEofApp = withOptions "actor" "process_io_read_eof"
          "NativeProcessIOReadEofContract.main/0" { actorVendor = actorBigintVendor; };
        ioOptionsApp = native "io_options"
          "NativeIOOptionsContract.standard/0" bigintVendor;
        actorIOOptionsApp = withOptions "actor" "io_options"
          "NativeIOOptionsContract.actors/0" { actorVendor = actorBigintVendor; };
        processBinaryInputApp = withOptions "actor" "process_binary_input"
          "NativeProcessBinaryInputContract.main/0" { actorVendor = actorBigintVendor; };
        dynamicStructApp = native "dynamic_struct"
          "NativeDynamicStructContract.main/0" null;
        dateTimeConstructionApp = native "datetime_from_naive"
          "NativeDateTimeConstructionContract.main/0" bigintVendor;
        dateTimeFromNaiveApp = native "datetime_from_naive"
          "NativeDateTimeFromNaiveContract.main/0" bigintVendor;
        nonISODateTimeApp = native "datetime_non_iso"
          "NativeNonISODateTimeContract.main/0" bigintVendor;
        calendarDurationInputsApp = withOptions "native" "calendar_duration_inputs"
          "NativeCalendarDurationInputsContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        calendarPublicShiftsApp = withOptions "native" "calendar_public_shifts"
          "NativeCalendarPublicShiftsContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        calendarDateRangeApp = native "calendar_date_range"
          "NativeCalendarDateRangeContract.main/0" bigintVendor;
        calendarDateRangeWarningApp = native "calendar_date_range"
          "NativeCalendarDateRangeContract.descending_warning/0" bigintVendor;
      };
      inherit (independentPrerequisites)
        dynamicStructApp dateTimeConstructionApp dateTimeFromNaiveApp
        nonISODateTimeApp calendarDurationInputsApp calendarPublicShiftsApp
        calendarDateRangeApp calendarDateRangeWarningApp
        rawFileApp rawFileActor cookedFileActor cookedFileIoBeforeOpenActor
        dynamicFileModesApp rawFileAliasApp fileDescriptorNative
        fileDescriptorActor publicFileOpenApp stringUtf8App
        stringUtf8CorpusApp stringByteSliceApp stringByteSliceBare
        standardInputApp malformedInputApp inputBufferBoundaryApp
        publicReadsApp actorInputApp processIOInputApp
        processIOReadEofApp ioOptionsApp actorIOOptionsApp
        processBinaryInputApp
        mapIteratorApp mapLookupActor posixTimeApp
        barePosixTimeApp actorTimeNormalizationApp erlangTimeOffsetApp
        erlangClockArgumentsApp calendarCompatibilityApp missingCalendarRolloverApp
        actorExceptionMessageApp actorUndefinedRescueApp ioWriteApp
        bareIoWriteApp actorIoWriteApp binaryDeviceApp
        binaryDeviceBare processBinaryOutputApp runtimeCodeApp
        binaryReplaceApp binaryReplaceDeprecatedApp binaryAtomApp
        binaryAtomBare binaryAtomActor strictFloatApp
        strictFloatBare strictFloatListBare erlangBinaryToListApp
        compiledBinaryPatternApp binaryStringApp
        unicodeNormalizationApp stringUnicodeApp malformedGraphemeApp
        bareMalformedGraphemeApp jaroSimilarityApp bareJaroSimilarityApp
        unicodeCodepointApp bareUnicodeCodepointApp unicodeFlatCodepointApp
        bareUnicodeFlatCodepointApp unicodeImproperCodepointApp unicodeGraphemeApp
        bareUnicodeGraphemeApp unicodeCharlistGraphemeApp unicodeTitlecaseApp
        bareUnicodeTitlecaseApp stringRegexIntegerApp stringCaseModesApp
        regexPatternInspectionApp stringWhitespaceApp stringCapitalizeApp
        bareStringCapitalizeApp stringEdgesApp stringEdgesBare
        stringPaddingApp nestedCodepointApp nestedGraphemeApp
        nestedGraphemeBare erlangStringLengthApp erlangStringLengthBare
        improperGraphemeApp bareImproperLength bareImproperGrapheme
        bareImproperCodepoint stringCharacterTraitsApp stringBagDistanceApp
        unicodeRescueApp bareUnicodeRescueApp stringNormalizeOnly
        stringRangeSliceApp stringLegacySliceApp stringSplitOptionsApp
        stringSplitterApp stringSplitterSelected unicodeImproperApp
        unicodeStringBare
        filenameApp filenameJoinOnlyApp fileErrorsApp
        cwdErrorApp listDirectoryApp filesystemMutationApp
        bareFileMutationApp fileLinksApp bareCreateLinkApp
        changeDirectoryApp pathWildcardApp actorPathWildcardApp
        barePathWildcardApp nulPathWildcardApp fileTypeApp
        copyFileApp bareCopyFileApp renameFileApp
        bareRenameFileApp safeRelativePathApp actorSafeRelativePathApp
        bareSafeRelativePathApp bareFileInfoApp systemHomeApp
        requiredHomeApp readFileApp writeFileApp
        bareWriteFileApp osEnvironmentApp workingDirectoryApp
        workingDirectoryOnlyApp findExecutableApp pathAbsnameApp
        barePathAbsnameApp pathLexicalApp pathLexicalHomeApp
        barePathExpandApp pathMissingCwdApp pathChardataApp
        barePathChardataApp pathArgumentApp barePathArgumentApp
        fileInfoApp localCalendarApp calendarStrftimeApp
        processIOStreamApp
        calendarUnixApp systemTimeNormalizationApp calendarConfigurationApp
        configuredDateTimeApp calendarISODaysApp dateTimeUnixApp
        dateTimeShiftZoneApp dateGregorianOperationsApp calendarISOTextApp
        dateTimeISOTextApp dateTimeISOOutputApp calendarISOIodataApp
        gregorianEpochApp calendarErlangTuplesApp naiveErlangTuplesApp
        calendarUTCProjectionsApp calendarISOShiftsApp calendarDurationParsingApp
        calendarDatePartsApp calendarDayBoundariesApp naiveTimeComparisonApp
        timeFractionOperationsApp dateTimeAddFormatApp naiveTimeAddApp
        calendarFixedUnitsApp dateTimeComparisonApp dateTimeNowApp
        dateTimeUtcNowApp
        pureActorExceptionApp functionMfaApp erlangAtomErrorApp erlangAtomErrorActor
        erlangMatchErrorApp erlangMatchErrorActor processDictionarySnapshotApp processDictionarySnapshotActor;
      runtimeApplications = {
        inherit
          processAliasApp processMonitorApp processInfoApp processInfoAccounting processHibernateApp processHibernateRoot
          processInfoAliases processMonitorInformationApp processGroupLeaderApp
          directGroupLeaderApp actorMapKeysApp processSpawnApp
          uniqueIntegerNative uniqueIntegerActors systemInformationActor
          operatingSystemProcessIdActor registryUniqueApp registryDuplicateApp
          registryKeyPartitionApp registryCleanupApp registryLockApp
          registryTypedLockApp taskLifecycleApp taskStartContextApp
          recursiveActorExitApp recursiveExitInspectionApp recursiveExitJoinApp
          taskAwaitApp taskAwaitManyApp taskShutdownApp
          pinnedMessagePayloadApp taskYieldIgnoreApp taskYieldManyApp
          registryListenersApp etsTablesApp etsLookupDefaultApp
          processTimerApp unicodeConversionApp unicodeConversionErrors
          staticApplyApp tupleUpdateApp systemInformationApp
          operatingSystemProcessIdApp localNodeApp iodataApp
          operatingSystemClockApp portableTermHashApp binaryBasicsApp;
      } // registryStartupApps;
      # Every group in the closure audit has an ARM64 status. Reading
      # the catalog inspects names and reasons only. The Linux AMD64
      # products themselves are inputs only to the closure audit.
      applicationAuditGroups = let
        group = roots: { inherit roots; };
        family = apps: group (builtins.attrValues apps);
        excluded = reason: roots: { inherit roots reason; };
      in {
        compilers = excluded "sdkLinuxArm64HardwareCheck and macosSdkLinkCheck compile and run fixtures with the ARM64 toolchains."
          [ portableCompiler arm64Compiler sdkFixture sdkLinuxAmd64 sdkLinuxArm64 ];
        windows = excluded "windowsCompiler and windowsSdk exercise Windows AMD64. Windows ARM64 remains separate."
          [ windowsAmd64Compiler windowsAmd64Sdk windowsSdkPrograms ];
        macos = excluded "macosSdkCheck, macosSdkLinkCheck and macosArm64App.developmentCheck run on macOS and have no Linux form."
          [ macosArm64Compiler macosSdk macosSdkCheck macosSdkLinkPrograms macosArm64App.development ];
        wasi = excluded "wasiCompilerProbe checks the WASI compiler. arm64SdkExecution runs the guest output under Wasmtime."
          [ wasiCompiler wasiCompilerBundle wasiSourceApplication ];

        cli-preference = group [ cliPreference ];
        runtime-code = group [ runtimeCodeEvidence ];
        basic-examples = group [
          applications.hello applications.calls applications.puts
          applications.defaults applications.sigil applications.pruned
        ];
        standalone = group [ independentStandalone ];
        applications = group [ independentApplications ];
        enumerable = group [ independentEnumerable ];
        projects = group [ independentProjects ];
        project-source = group [ projectSourceNative ];
        erlang = group [ independentErlang ];
        erlang-functions = group [ independentErlangFunctions ];
        erlang-manifest = group [ independentErlangManifest ];
        erlang-actors = group [ independentErlangActors ];
        erlang-native = group [ erlangNativeApplication ];
        actor-transfer = group [ actorTransferSource ];
        in-place = group [ inPlaceSource ];
        supervisor = group [ supervisorApplication ];
        rust-crate = group [ rustCrateExample ];
        stdlib-version = group [ stdlibVersionMixApp ];
        etf-workers = group [ etfWorker etfBinaryWorker etfIntegerWorker etfAtomWorker etfTermWorker ];
        prime-job = group [ primeJobWorker ];

        stdlib-native = family stdlibNativeApplications;
        upstream-direct = family upstreamDirectApps;
        prerequisites = family independentPrerequisites;
        io-stream = family ioStreamApps;
        binary-input = family binaryInputApps;
        utf8-bare = group stringUtf8Bare;
        file-stream = group [ fileStreamEvidence.app fileStreamCountEvidence.app ];
        values = family independentValues;
        pruning = family pruningApplications;
        actors = family actorApplications;
        upstream-source = family upstreamSourceApps;
        ffi = group [ cScalars cCallbacks sharedLibraryApplication ];
        graphemes = group [ emojiGraphemeApp graphemeRuleApp ];
        unicode-case = group [ unicodeCaseContextApp ];
        string-normalization = group [ stringNormalizationConformanceApp ];
        runtime = family runtimeApplications;
        numeric = family numericApplications;
        math = family mathApplications;
        snippets = family snippetApplications;
        patterns = family (patternApplications // { inherit conditionLoop; });
        tail = family tailApplications;
        bits = family bitApplications;
        comprehensions = family comprehensionApplications;
        processes = family processApplications;
        network = family networkApplications;
      };
      erlangManifestSources = pkgs.lib.fileset.toSource {
        root = ./tests/project/erlang-manifest;
        fileset = pkgs.lib.fileset.unions [
          ./tests/project/erlang-manifest/lib
          ./tests/project/erlang-manifest/mix.exs
        ];
      };
      erlangManifestInputs = "${erlangManifestSources} ${./tests/erlang/translation_basics.erl} ${./tests/erlang/translation_effects.erl} ${./tests/erlang/native-manifest.txt}";
      erlangActorInputs = "${./tests/project/erlang-manifest/mix.exs} ${./tests/erlang/translation_effects.erl} ${./tests/erlang/inputs/translation_effects.calls}";
      independentErlangActors = independentTest "erlang-actors" ./tests/m0/erlang-actors.sh
        "${erlangActorInputs} rust" "";
      erlangActorOracle = pkgs.runCommand "exnative-erlang-actor-oracle" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        bash ${./tests/m0/erlang-actors.sh} ${erlangActorInputs} oracle
      '';
      erlangActorComparison = pkgs.runCommand "exnative-erlang-actor-comparison" {} ''
        diff -ru ${erlangActorOracle} ${independentErlangActors}
        cp ${independentErlangActors}/entries.txt "$out"
      '';
      independentErlangManifest = independentTest "erlang-manifest" ./tests/m0/erlang-manifest.sh
        "${erlangManifestInputs} rust ${dynamicFloatShort}/lib" "";
      erlangManifestOracle = pkgs.runCommand "exnative-erlang-manifest-oracle" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        bash ${./tests/m0/erlang-manifest.sh} ${erlangManifestInputs} oracle ${./tests/project/erlang-manifest/verify.exs}
      '';
      erlangManifestComparison = pkgs.runCommand "exnative-erlang-manifest-comparison" {} ''
        diff -ru ${erlangManifestOracle} ${independentErlangManifest}
        touch "$out"
      '';
      # Use the locked Hex archive directly. The complete Phoenix dependency
      # tree invokes Mix and cannot be an input of the Rust compilation.
      telemetrySource = let
        line = pkgs.lib.findFirst (pkgs.lib.hasPrefix "  \"telemetry\":") (throw "missing telemetry lock")
          (pkgs.lib.splitString "\n" (builtins.readFile ./tests/phoenix/mix.lock));
        parts = builtins.match ''.*:telemetry, "([^"]+)", .*"hexpm", "([0-9a-f]{64})"}.*'' line;
        archive = pkgs.fetchurl {
          url = "https://repo.hex.pm/tarballs/telemetry-${builtins.elemAt parts 0}.tar";
          sha256 = builtins.elemAt parts 1;
        };
      in pkgs.runCommand "exnative-telemetry-source" {} ''
        mkdir "$out"
        tar -xf ${archive} contents.tar.gz
        tar -xzf contents.tar.gz --strip-components=1 -C "$out" src/telemetry.erl src/telemetry_app.erl src/telemetry_sup.erl src/telemetry_pt.erl src/telemetry_ets.erl src/telemetry_handler_table.erl src/telemetry_test.erl src/telemetry.hrl
      '';
      independentErlangFunctions = independentTest "erlang-functions" ./tests/m0/independent-erlang-functions.sh
        "${./tests/erlang/translation_basics.erl} rust ${./tests/erlang/translation_effects.erl} ${./tests/project/gen-server/otp_counter.erl} ${./tests/project/gen-server/monitored.ex} ${./tests/project/gen-server/monitored-stop.ex} ${telemetrySource} ${beam.erlang.src}/lib/kernel/include/logger.hrl" "";
      erlangFunctionsOracle = pkgs.runCommand "exnative-erlang-functions-oracle" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
      } ''
        bash ${./tests/m0/independent-erlang-functions.sh} ${./tests/erlang/translation_basics.erl} oracle ${./tests/erlang/translation_effects.erl} ${./tests/project/gen-server/otp_counter.erl} ${./tests/project/gen-server/monitored.ex} ${./tests/project/gen-server/monitored-stop.ex} ${telemetrySource}
      '';
      erlangSourceComparison = pkgs.runCommand "exnative-erlang-source-comparison" {} ''
        diff -ru ${erlangFunctionsOracle} ${independentErlangFunctions}
        touch "$out"
      '';
      # Compare failures separately from the application lifecycle programs.
      independentErlang = independentTest "erlang" ./tests/m0/independent-erlang.sh
        "${./tests/project/erlangdep} rust" "";
      erlangOracle = pkgs.runCommand "exnative-erlang-oracle" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
      } ''
        bash ${./tests/m0/independent-erlang.sh} ${./tests/project/erlangdep} oracle
      '';
      # Isolate independent source checks so a project test does not
      # rebuild the standalone programs or exercise the VM oracle.
      independentTest = name: script: arguments: result:
        pkgs.runCommand "exnative-independent-source-${name}" {
        # Publish generated Elixir separately from the tested programs.
        # The comparison reads these sources only after compilation has
        # succeeded without an Elixir executable.
        outputs = [ "out" "scriptSources" ] ++ pkgs.lib.optional (name == "project-source") "roleReports";
        nativeBuildInputs = [ independentCompiler rust pkgs.jq ];
      } ''
        export CARGO_HOME="$TMPDIR/cargo"
        mkdir -p "$CARGO_HOME"
        cat >"$CARGO_HOME/config.toml" <<'VENDOR'
        [source.crates-io]
        replace-with = "vendored"
        [source.vendored]
        directory = "${independentVendor}"
        VENDOR
        export EXN_ELIXIR=/no/elixir EXN_FRONTEND=/no/frontend EXN_PARSER=/no/parser
        mkdir -p "$scriptSources"
        capture_parser_source() {
          local dir="$scriptSources/$1" file=$2 hash tmp
          mkdir -p "$dir"
          hash="$(sha256sum "$file" | cut -d' ' -f1)"
          tmp="$dir/.tmp-$hash-$$-$RANDOM"
          cp "$file" "$tmp"
          mv -f "$tmp" "$dir/$hash.''${file##*.}"
        }
        export -f capture_parser_source
        source ${./tests/m0/independent-build.sh}
        for tool in erl elixir mix; do
          if command -v "$tool"; then exit 1; fi
        done
        bash ${script} ${arguments}
        ${result}
      '';
      independentStandalone = independentTest "standalone" ./tests/m0/independent.sh
        "${independentFixtures} ${dynamicRegexPcre2.out}/lib ${dynamicFloatShort}/lib"
        ''cp receivers.out "$out"'';
      independentApplications = independentTest "applications" ./tests/m0/independent-applications.sh
        "${independentProjectFixtures} rust ${./tests/m0/independent-logger.sh} ${dynamicFloatShort}/lib" "";
      applicationOracle = pkgs.runCommand "exnative-application-oracle" {
        LC_ALL = "C.UTF-8";
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
      } ''
        bash ${./tests/m0/independent-applications.sh} ${independentProjectFixtures} oracle ${./tests/m0/independent-logger.sh}
      '';
      # Run each fixture independently. Only the comparison may see both
      # build products. The closure audit follows each Rust derivation.
      applicationFixture = { name, script, project ? null, arm64Programs ? {} }:
        let
          arguments = mode: "${./tests/m0/independent-observe.sh} ${mode}"
            + pkgs.lib.optionalString (project != null) " ${project}";
          native = independentTest name script (arguments "rust") "";
          oracle = pkgs.runCommand "exnative-${name}-oracle" {
            nativeBuildInputs = [ elixir beam.erlang ];
            ERL_FLAGS = "+S 2:2";
          } ''
            bash ${script} ${arguments "oracle"}
          '';
        in {
          inherit native name oracle project arm64Programs;
          comparison = pkgs.runCommand "exnative-${name}-comparison" {} ''
            diff -ru ${oracle} ${native}
            # Once a fixture has per-program coverage, every host transcript
            # needs a row, including those still waiting for an ARM64 run.
            ${pkgs.lib.optionalString (arm64Programs != {}) ''
              printf '%s\n' ${pkgs.lib.escapeShellArgs (builtins.attrNames arm64Programs)} > expected
              find ${oracle} -mindepth 1 -maxdepth 1 -printf '%f\n' | LC_ALL=C sort > actual
              diff -u expected actual
            ''}
            touch "$out"
          '';
        };
      applicationFixtures = {
        callbackTraces = applicationFixture {
          name = "callback-traces";
          script = ./tests/m0/independent-callback-traces.sh;
          project = ./tests/m0/callback-traces;
          arm64Programs = {
            callbacks = { suffix = ""; verified = true; };
            defaults = { suffix = "-default-worker"; verified = false; };
          };
        };
        framePaths = applicationFixture {
          name = "frame-paths";
          script = ./tests/m0/independent-frame-paths.sh;
          project = ./tests/project/frame-paths.ex;
          arm64Programs = {
            actor = { suffix = "-actor"; verified = false; };
            native = { suffix = "-native"; verified = false; };
            mix = { suffix = "-mix"; verified = false; };
          };
        };
        reports = applicationFixture { name = "reports"; script = ./tests/m0/independent-reports.sh; };
        registry = applicationFixture { name = "registry"; script = ./tests/m0/independent-registry.sh; };
      };
      # The guest receives only source. Pair its output with Elixir here.
      arm64ApplicationCatalog = pkgs.writeText "arm64-applications.tsv" (
        pkgs.lib.concatMapStrings (fixture:
          if fixture.arm64Programs == {} then "${fixture.name}\t-\n"
          else pkgs.lib.concatStrings (pkgs.lib.mapAttrsToList (output: program:
            let reference = if program.verified then "${fixture.oracle}/${output}" else "-";
            in "${fixture.name}${program.suffix}\t${reference}\n") fixture.arm64Programs)
        ) (builtins.attrValues applicationFixtures)
        + pkgs.lib.concatStrings (pkgs.lib.mapAttrsToList (name: entry:
          let status = if entry ? reason then "!\t${entry.reason}" else "-";
          in "${name}\t${status}\n") applicationAuditGroups)
      );
      reportComparison = applicationFixtures.reports.comparison;
      projectSourceScript = ./tests/m0/independent-project-source.sh;
      # Feed the same generated Elixir to the parser corpus and actor
      # diagnostics without making parser checks compile every project.
      supervisorVariants = pkgs.runCommand "exnative-supervisor-variants" {} ''
        mkdir "$out"
        cd "$out"
        file=${./tests/project/gen-server/supervised-clauses.ex}
        sed '/def child_spec({parent, false})/,/^  end/s/:start_link/:other/' "$file" >wrong-start.ex
        sed '/def child_spec({parent, false})/,/^  end/s/id: :conditional/id: :other/' "$file" >wrong-id.ex
        sed 's/restart: :temporary/restart: :invalid/' "$file" >wrong-policy.ex
        sed 's/shutdown: :infinity/shutdown: 4294967295/' "$file" >last-delay.ex
        sed 's/4294967295/4294967296/' last-delay.ex >wide-delay.ex
        sed 's/4294967295/-1/' last-delay.ex >negative-delay.ex
        sed 's/shutdown: :infinity/type: :supervisor/;s/shutdown: :brutal_kill/type: :worker/' "$file" >implicit-delay.ex
        # Both delay cases succeed. A stale substitution must not turn
        # either check into a second run of the unchanged fixture.
        changed() {
          test -s "$1" && test -s "$2" || exit 1
          if cmp -s "$1" "$2"; then
            echo "Unchanged supervisor variant $2" >&2
            exit 1
          else
            test "$?" = 1 || exit 1
          fi
        }
        for variant in wrong-start wrong-id wrong-policy last-delay implicit-delay; do
          changed "$file" "$variant.ex"
        done
        changed last-delay.ex wide-delay.ex
        changed last-delay.ex negative-delay.ex
        file=${./tests/project/gen-server/supervisor-init.ex}
        sed '/def start_link(input), do:/d' "$file" >missing-arity.ex
        changed "$file" missing-arity.ex
      '';
      projectSourceArgs = [
        "keyword-choice-native ${./tests/project/keyword-choice.ex} native KeywordChoice.main"
        "keyword-choice-actor ${./tests/project/keyword-choice.ex} actor KeywordChoice.main"
        "empty-options-native ${./tests/project/empty-options.ex} native EmptyOptions.main"
        "empty-options-actor ${./tests/project/empty-options.ex} actor EmptyOptions.main"
        "binary-copy-native ${./tests/project/binary-copy.ex} native BinaryCopy.main"
        "binary-copy-actor ${./tests/project/binary-copy.ex} actor BinaryCopy.main"
        "stream-without-enum ${./tests/stdlib/native/stream_without_enum.ex} native StreamWithoutEnum.main"
        "unread-values ${./tests/project/unread-values.ex} native UnreadValues.main"
        "unread-values-actor ${./tests/project/unread-values.ex} actor UnreadValues.main"
        "raising-parts ${./tests/project/raising-parts.ex} native RaisingParts.main"
        "raising-parts-actor ${./tests/project/raising-parts.ex} actor RaisingParts.main"
        "raising-branches ${./tests/project/raising-branches.ex} native RaisingBranches.main"
        "raising-branches-actor ${./tests/project/raising-branches.ex} actor RaisingBranches.main"
        "raised-again ${./tests/project/raised-again.ex} native RaisedAgain.main"
        "raised-again-actor ${./tests/project/raised-again.ex} actor RaisedAgain.actor"
        "report-values ${./tests/project/report-values.ex} native ReportValues.main"
        "report-values-actor ${./tests/project/report-values.ex} actor ReportValues.main"
        "regex-clause ${./tests/project/regex-clause.ex} actor RegexClause.run"
        "clause-arguments ${./tests/project/clause-arguments.ex} native ClauseArguments.regexes"
        "clause-arguments-actor ${./tests/project/clause-arguments.ex} actor ClauseArguments.regexes"
        "stream-shown ${./tests/project/stream-shown.ex} native StreamShown.main"
        "stream-shown-actor ${./tests/project/stream-shown.ex} actor StreamShown.actor"
        "stream-without-enum-actor ${./tests/stdlib/native/stream_without_enum.ex} actor StreamWithoutEnum.main"
        "kept-native ${./tests/m0/independent-location.ex} native KeptDefinition.run"
        "kept-actor ${./tests/m0/independent-location.ex} actor KeptDefinition.run"
        "frame-paths-native ${./tests/project/frame-paths.ex} native FramePaths.run"
        "frame-paths-actor ${./tests/project/frame-paths.ex} actor FramePaths.run"
        "app-defaults-native ${./tests/project/application-defaults.ex} native AppClient.run"
        "app-defaults-actor ${./tests/project/application-defaults.ex} actor AppClient.run"
        "child-defaults-native ${./tests/project/child-defaults.ex} native ChildDefaults.run"
        "child-defaults-actor ${./tests/project/child-defaults.ex} actor ChildDefaults.run"
        "recursive-callback-native ${./tests/project/recursive-callback.ex} native RecursiveCallback.main"
        "recursive-callback-actor ${./tests/project/recursive-callback.ex} actor RecursiveCallback.main"
        "recursive-catch-native ${./tests/project/recursive-catch.ex} native RecursiveCatch.run"
        "recursive-catch-actor ${./tests/project/recursive-catch.ex} actor RecursiveCatch.run"
        "recursive-prefix-native ${./tests/project/recursive-prefix.ex} native RecursivePrefix.run"
        "recursive-prefix-actor ${./tests/project/recursive-prefix.ex} actor RecursivePrefix.run"
        "inspect-own-native ${./tests/project/inspect-own.ex} native InspectOwn.run"
        "inspect-own-actor ${./tests/project/inspect-own.ex} actor InspectOwn.run"
        "inspect-derived-native ${./tests/project/inspect-derived.ex} native InspectDerived.run"
        "inspect-derived-actor ${./tests/project/inspect-derived.ex} actor InspectDerived.run"
        "message-values-native ${./tests/project/message-values.ex} native MessageValues.run"
        "message-values-actor ${./tests/project/message-values.ex} actor MessageValues.run"
        "inspect-message-native ${./tests/project/inspect-message.ex} native InspectMessage.run"
        "inspect-message-actor ${./tests/project/inspect-message.ex} actor InspectMessage.run"
        "inspect-forms-native ${./tests/project/inspect-forms.ex} native InspectForms.run"
        "inspect-forms-actor ${./tests/project/inspect-forms.ex} actor InspectForms.run"
        "uncaught-key-native ${./tests/project/uncaught-key.ex} native UncaughtKey.run"
        "uncaught-key-actor ${./tests/project/uncaught-key.ex} actor UncaughtKey.run"
        "main-exits-native ${./tests/project/main-exits.ex} native MainExits.run"
        "main-exits-actor ${./tests/project/main-exits.ex} actor MainExits.run"
        "unmatched-calls-native ${./tests/project/unmatched-calls.ex} native UnmatchedCalls.run"
        "unmatched-calls-actor ${./tests/project/unmatched-calls.ex} actor UnmatchedCalls.run"
        "failing-calls-native ${./tests/project/failing-calls.ex} native FailingCalls.run"
        "failing-calls-actor ${./tests/project/failing-calls.ex} actor FailingCalls.run"
        "catch-library-exception-native ${./tests/project/catch-library-exception.ex} native CatchLibraryException.run"
        "catch-library-exception-actor ${./tests/project/catch-library-exception.ex} actor CatchLibraryException.run"
        "empty-keys-native ${./tests/project/empty-keys.ex} native EmptyKeys.run"
        "empty-keys-actor ${./tests/project/empty-keys.ex} actor EmptyKeys.run"
        "catch-bad-argument-native ${./tests/project/catch-bad-argument.ex} native CatchBadArgument.run"
        "catch-bad-argument-actor ${./tests/project/catch-bad-argument.ex} actor CatchBadArgument.run"
        "raise-in-process ${./tests/project/raise-in-process.ex} actor RaiseInProcess.run"
        "event-stack ${./tests/project/event-stack.ex} actor EventStack.run"
        "exit-reasons ${./tests/project/exit-reasons.ex} actor ExitReasons.run"
        "exit-reasons-library ${./tests/project/exit-reasons.ex} actor ExitReasons.library"
        "exit-reasons-observed ${./tests/project/exit-reasons.ex} actor ExitReasons.observed"
        "last-conversion ${./tests/project/last-conversion.ex} native LastConversion.caught"
        "last-conversion-actor ${./tests/project/last-conversion.ex} actor LastConversion.caught"
        "last-conversion-watched ${./tests/project/last-conversion.ex} actor LastConversion.watched"
        "library-stack ${./tests/project/library-stack.ex} native LibraryStack.handled"
        "library-stack-actor ${./tests/project/library-stack.ex} actor LibraryStack.handled"
        "library-stack-watched ${./tests/project/library-stack.ex} actor LibraryStack.watched"
        "empty-stack ${./tests/project/empty-stack.ex} native EmptyStack.handled"
        "empty-stack-randoms ${./tests/project/empty-stack.ex} native EmptyStack.randoms"
        "empty-stack-actor ${./tests/project/empty-stack.ex} actor EmptyStack.handled"
        "empty-stack-watched ${./tests/project/empty-stack.ex} actor EmptyStack.watched"
        "process-random ${./tests/project/process-random.ex} actor ProcessRandom.run"
        "process-random-uniform ${./tests/project/process-random.ex} actor ProcessRandom.uniform_alone"
        "process-random-legacy ${./tests/project/process-random.ex} actor ProcessRandom.legacy_alone"
        "empty-stack-randoms-actor ${./tests/project/empty-stack.ex} actor EmptyStack.randoms"
        "extrema-alone-range ${./tests/stdlib/native/extrema_alone.ex} native ExtremaAlone.Case01.main"
        "extrema-alone-stream ${./tests/stdlib/native/extrema_alone.ex} actor ExtremaAlone.Case06.main"
        "extrema-alone-empty ${./tests/stdlib/native/extrema_alone.ex} native ExtremaAlone.Case15.main"
        "process-reports ${./tests/project/process-reports.ex} actor ProcessReports.run"
        "message-layout-native ${./tests/project/message-layout.ex} native MessageLayout.run"
        "message-layout-actor ${./tests/project/message-layout.ex} actor MessageLayout.run"
        "mixed-rescue-native ${./tests/project/mixed-rescue.ex} native MixedRescue.run"
        "mixed-rescue-actor ${./tests/project/mixed-rescue.ex} actor MixedRescue.run"
        "boolean-rescue-native ${./tests/project/boolean-rescue.ex} native BooleanRescue.run"
        "boolean-rescue-actor ${./tests/project/boolean-rescue.ex} actor BooleanRescue.run"
        "rescue-order-native ${./tests/project/rescue-order.ex} native RescueOrder.run"
        "rescue-order-actor ${./tests/project/rescue-order.ex} actor RescueOrder.run"
        "builtin-stacktrace-native ${./tests/project/builtin-stacktrace.ex} native BuiltinStack.run"
        "builtin-stacktrace-actor ${./tests/project/builtin-stacktrace.ex} actor BuiltinStack.run"
        "table-stacktrace ${./tests/project/table-stacktrace.ex} actor TableStack.run"
        "table-existence ${./tests/project/table-existence.ex} actor TableExists.run"
        "reraise-native ${./tests/project/reraise.ex} native RepeatedFailure.run"
        "reraise-actor ${./tests/project/reraise.ex} actor RepeatedFailure.run"
        "selected-exception-native ${./tests/project/selected-exception.ex} native SelectedException.run"
        "selected-exception-actor ${./tests/project/selected-exception.ex} actor SelectedException.run"
        "exunit-assertions ${./tests/project/exunit-assertions.ex} actor AssertionContract.run"
        "bound-erlang-native ${./tests/project/bound-erlang.ex} native ErlangRescue.run"
        "bound-erlang-actor ${./tests/project/bound-erlang.ex} actor ErlangRescue.run"
        "mixed-arithmetic-native ${./tests/project/mixed-arithmetic.ex} native ArithmeticCases.run"
        "mixed-arithmetic-actor ${./tests/project/mixed-arithmetic.ex} actor ArithmeticCases.run"
        "mixed-undefined-native ${./tests/project/mixed-undefined.ex} native MixedUndefined.run"
        "mixed-undefined-actor ${./tests/project/mixed-undefined.ex} actor MixedUndefined.run"
        "protocol-dispatch-native ${./tests/project/protocol-dispatch.ex} native CustomProtocol.run"
        "protocol-dispatch-actor ${./tests/project/protocol-dispatch.ex} actor CustomProtocol.run"
        "mixed-protocol-native ${./tests/project/mixed-protocol.ex} native MixedProtocol.run"
        "mixed-protocol-actor ${./tests/project/mixed-protocol.ex} actor MixedProtocol.run"
        "bound-device-replies ${./tests/project/dynamic-erlang-error/bound-replies.ex} actor BoundDeviceReply.main"
        "dead-link ${./tests/project/dead-link.ex} actor DeadLink.run"
        "table-delete ${./tests/project/table-delete.ex} actor DropTable.run"
        "dynamic-error-native ${./tests/project/dynamic-erlang-error/normalize.ex} native DynamicErlangError.main"
        "child-specifications-native ${./tests/project/child-specifications.ex} native ChildChecks.run"
        "child-specifications-actor ${./tests/project/child-specifications.ex} actor ChildChecks.run"
        "bound-child-specs-native ${./tests/project/bound-child-specs.ex} native BoundSpecs.run"
        "bound-child-specs-actor ${./tests/project/bound-child-specs.ex} actor BoundSpecs.run"
        "child-modules-native ${./tests/project/child-modules.ex} native ChildModules.run"
        "child-modules-actor ${./tests/project/child-modules.ex} actor ChildModules.run"
        "supervisor-flags-native ${./tests/project/supervisor-flags.ex} native Flags.run"
        "supervisor-flags-actor ${./tests/project/supervisor-flags.ex} actor Flags.run"
        "supervisor-callbacks-native ${./tests/project/supervisor-callbacks.ex} native InitChecks.run"
        "supervisor-callbacks-actor ${./tests/project/supervisor-callbacks.ex} actor InitChecks.run"
        "guard-location-native ${./tests/m0/independent-guard-location.ex} native OriginClient.run"
        "guard-location-actor ${./tests/m0/independent-guard-location.ex} actor OriginClient.run"
        "module-exports-native ${./tests/project/module-exports.ex} native ProbeExports.run"
        "module-exports-actor ${./tests/project/module-exports.ex} actor ProbeExports.run"
        "forwarded-child-errors-native ${./tests/project/forwarded-child-errors.ex} native ForwardChild.run"
        "forwarded-child-errors-actor ${./tests/project/forwarded-child-errors.ex} actor ForwardChild.run"
        "receiver-identity-native ${./tests/project/receiver-identity.ex} native ReceiverProbe.run"
        "receiver-identity-actor ${./tests/project/receiver-identity.ex} actor ReceiverProbe.run"
        "capture-identity-native ${./tests/project/capture-identity.ex} native CaptureIdentity.run"
        "capture-identity-actor ${./tests/project/capture-identity.ex} actor CaptureIdentity.run"
        "adapter-identity-native ${./tests/project/adapter-identity.ex} native AdapterIdentity.run"
        "adapter-identity-actor ${./tests/project/adapter-identity.ex} actor AdapterIdentity.run"
        "distinct-modules-native ${./tests/project/distinct-modules.ex} native BothIdentity.run"
        "distinct-modules-actor ${./tests/project/distinct-modules.ex} actor BothIdentity.run"
        "primitive-modules-native ${./tests/project/primitive-modules.ex} native BuiltinIdentity.run"
        "primitive-modules-actor ${./tests/project/primitive-modules.ex} actor BuiltinIdentity.run"
        "guard-defaults-native ${./tests/m0/independent-guards.ex} native GuardClient.main"
        "guard-defaults-actor ${./tests/m0/independent-guards.ex} actor GuardClient.main"
        "override-native ${./tests/expander/cases/overridable.ex} native OverrideRunner.main"
        "override-actor ${./tests/expander/cases/overridable.ex} actor OverrideRunner.main"
        "override-behaviour ${./tests/expander/cases/override-behaviour.ex} actor BehaviourClient.run"
        "override-contracts-native ${./tests/expander/cases/override-contracts.ex} native OtpContract.run"
        "override-contracts-actor ${./tests/expander/cases/override-contracts.ex} actor OtpContract.run"
        "override-info-native ${./tests/expander/cases/override-info.ex} native PriceClient.run"
        "override-info-actor ${./tests/expander/cases/override-info.ex} actor PriceClient.run"
        "debug-value-native ${./tests/expander/cases/debug-value.ex} native DebugValueProbe.run"
        "debug-value-actor ${./tests/expander/cases/debug-value.ex} actor DebugValueProbe.run"
        "bad-map-size-native ${./tests/expander/cases/bad-map-size.ex} native BadSize.run"
        "bad-map-size-actor ${./tests/expander/cases/bad-map-size.ex} actor BadSize.run"
        "char-list-native ${./tests/expander/cases/char-list.ex} native CharListProbe.run"
        "char-list-actor ${./tests/expander/cases/char-list.ex} actor CharListProbe.run"
        "delegate-native ${./tests/expander/cases/delegate.ex} native DelegateProbe.run"
        "delegate-actor ${./tests/expander/cases/delegate.ex} actor DelegateProbe.run"
        "destructure-native ${./tests/expander/cases/destructure.ex} native DestructureProbe.run"
        "destructure-actor ${./tests/expander/cases/destructure.ex} actor DestructureProbe.run"
        "alias-bang-native ${./tests/expander/cases/alias-bang.ex} native Owner.Client.run"
        "alias-bang-actor ${./tests/expander/cases/alias-bang.ex} actor Owner.Client.run"
        "override-macro-native ${./tests/expander/cases/override-macro.ex} native RuleClient.run"
        "override-macro-actor ${./tests/expander/cases/override-macro.ex} actor RuleClient.run"
        "override-otp ${./tests/expander/cases/override-otp.ex} actor CallbackRunner.run"
        "behaviour-attributes-native ${./tests/expander/cases/behaviour-attributes.ex} native Reading.main"
        "behaviour-attributes-actor ${./tests/expander/cases/behaviour-attributes.ex} actor Reading.main"
        "behaviour-reflection-native ${./tests/project/behaviour-reflection.ex} native Reflection.main"
        "behaviour-reflection-actor ${./tests/project/behaviour-reflection.ex} actor Reflection.main"
        "override-query-native ${./tests/expander/cases/override-query.ex} native OtpQueries.run"
        "override-query-actor ${./tests/expander/cases/override-query.ex} actor OtpQueries.run"
        "override-source-native ${./tests/expander/cases/override-source.ex} native ScoreClient.run"
        "override-source-actor ${./tests/expander/cases/override-source.ex} actor ScoreClient.run"
        "override-values-native ${./tests/expander/cases/override-values.ex} native EvaluateOverrides.run"
        "override-values-actor ${./tests/expander/cases/override-values.ex} actor EvaluateOverrides.run"
        "super-native ${./tests/expander/cases/super.ex} native Previous.main"
        "super-actor ${./tests/expander/cases/super.ex} actor Previous.main"
        "server-spec-native ${./tests/project/gen-server/defaults.ex} native Counter.metadata"
        "server-spec-actor ${./tests/project/gen-server/defaults.ex} actor Counter.metadata"
        "server-interop ${./tests/project/gen-server/interop.ex} actor Interop.main"
        "server-unexpected ${./tests/project/gen-server/unexpected.ex} actor Quiet.main"
        "server-missing-callbacks ${./tests/project/gen-server/missing-callbacks.ex} actor Implicit.main"
        "server-startup ${./tests/project/gen-server/startup.ex} actor NativeGenServerStartup.main"
        "server-system-change-dead ${./tests/project/gen-server/system-change-dead.ex} actor ChangeFailure.run"
        "server-system-change-timer ${./tests/project/gen-server/system-change-timer.ex} actor UpgradeTimer.run"
        "server-system-change-global ${./tests/project/gen-server/system-change-global.ex} actor GlobalUpgrade.run"
        "server-system-change-late ${./tests/project/gen-server/system-change-late.ex} actor LateUpgrade.run"
        "server-system-change-missing ${./tests/project/gen-server/system-change-missing.ex} actor BareChange.run"
        "server-system-change-default ${./tests/project/gen-server/system-change-default.ex} actor NoUpgrade.run"
        "server-system-change-wide ${./tests/project/gen-server/system-change-wide.ex} actor UpgradeShape.run"
        "server-system-change-queued ${./tests/project/gen-server/system-change-queued.ex} actor QueuedUpgrade.run"
        "server-system-change-edges ${./tests/project/gen-server/system-change-edges.ex} actor UpgradeEdges.run"
        "server-system-change ${./tests/project/gen-server/system-change.ex} actor UpgradeServer.run"
        "server-callback-fields ${./tests/project/gen-server/callback-fields.ex} actor CallbackFields.run"
        "server-directory-fields ${./tests/project/gen-server/directory-fields.ex} actor DirectoryFields.run"
        "server-with-callback ${./tests/project/gen-server/with-callback.ex} actor WithCallback.run"
        "server-with-directory ${./tests/project/gen-server/with-directory.ex} actor WithDirectory.run"
        "server-tagged-stack ${./tests/project/gen-server/tagged-stack.ex} actor TaggedStack.run"
        "server-atom-stack ${./tests/project/gen-server/atom-stack.ex} actor AtomStack.run"
        "server-stored-stack ${./tests/project/gen-server/stored-stack.ex} actor StoredStack.run"
        "server-supervisor-restarts ${./tests/project/gen-server/supervisor-restarts.ex} actor MultipleChildren.run"
        "server-supervisor-rollback ${./tests/project/gen-server/supervisor-rollback.ex} actor MultipleFailures.run"
        "server-supervisor-multiple ${./tests/project/gen-server/supervisor-multiple.ex} actor MultipleChildren.run"
        "server-supervisor-forward ${./tests/project/gen-server/supervisor-forward.ex} actor ForwardTree.run"
        "server-supervisor-choice ${./tests/project/gen-server/supervisor-choice.ex} actor ChooseTree.run"
        "server-forwarded-callback ${./tests/project/gen-server/forwarded-callback.ex} actor ForwardCallback.run"
        "server-callback-order ${./tests/project/gen-server/callback-order.ex} actor CallbackOrder.run"
        "server-selected-callback ${./tests/project/gen-server/selected-callback.ex} actor SelectServer.run"
        "server-relative-timers ${./tests/project/gen-server/relative-timers.ex} actor RelativeTimers.run"
        "server-map-stack ${./tests/project/gen-server/map-stack.ex} actor MapStack.run"
        "server-container-stacks ${./tests/project/gen-server/container-stacks.ex} actor ContainerStacks.run"
        "server-value-stack ${./tests/project/gen-server/value-stack.ex} actor ValueStack.run"
        "server-deferred-stack ${./tests/project/gen-server/deferred-stack.ex} actor DeferredStack.run"
        "server-bound-provider ${./tests/project/gen-server/bound-provider.ex} actor BoundDirectory.run"
        "server-provider-choice ${./tests/project/gen-server/provider-choice.ex} actor PickBook.run"
        "server-provider-helper ${./tests/project/gen-server/provider-helper.ex} actor ReturnedDirectory.run"
        "server-indirect-directory ${./tests/project/gen-server/indirect-directory.ex} actor IndirectAddress.run"
        "server-recursive-directory ${./tests/project/gen-server/recursive-directory.ex} actor RecursiveRoute.run"
        "server-returned-directory ${./tests/project/gen-server/returned-directory.ex} actor ReturnedAddress.run"
        "server-mixed-directory ${./tests/project/gen-server/mixed-directory.ex} actor SoloName.run"
        "server-mixed-protocol ${./tests/project/gen-server/mixed-protocol.ex} actor ChooseProtocol.run"
        "server-mixed-address ${./tests/project/gen-server/mixed-address.ex} actor MixedNames.run"
        "server-directory-monitor ${./tests/project/gen-server/directory-monitor.ex} actor MonitorClient.run"
        "server-directory-roles ${./tests/project/gen-server/directory-roles.ex} actor DirectoryRoles.run"
        "server-directory-casts ${./tests/project/gen-server/directory-casts.ex} actor SelectStart.run"
        "server-runtime-directory ${./tests/project/gen-server/runtime-directory.ex} actor SelectStart.run"
        "server-inline-choice ${./tests/project/gen-server/inline-choice.ex} actor SelectDirectory.run"
        "server-directory-choice ${./tests/project/gen-server/directory-choice.ex} actor SelectDirectory.run"
        "server-forwarded-missing ${./tests/project/gen-server/forwarded-missing.ex} actor MissClient.run"
        "server-forwarded-client ${./tests/project/gen-server/forwarded-client.ex} actor ForwardClient.run"
        "server-forwarded-directories ${./tests/project/gen-server/forwarded-directories.ex} actor AddressStart.run"
        "server-forwarded-names ${./tests/project/gen-server/forwarded-names.ex} actor StartForwarded.run"
        "server-supervisor-erlang ${./tests/project/gen-server/supervisor-erlang.ex} actor StartErlang.run"
        "server-supervisor-optional ${./tests/project/gen-server/supervisor-optional.ex} actor StartOptional.run"
        "server-supervisor-exception ${./tests/project/gen-server/supervisor-exception.ex} actor CrashStart.run"
        "server-supervisor-refusal ${./tests/project/gen-server/supervisor-refusal.ex} actor RejectTree.run"
        "server-supervisor-duplicate ${./tests/project/gen-server/supervisor-duplicate.ex} actor RejectTree.run"
        "server-supervisor-defaults ${./tests/project/gen-server/supervisor-defaults.ex} actor StartBare.run"
        "server-supervisor-validation ${./tests/project/gen-server/supervisor-validation.ex} actor ValidateStart.run"
        "server-supervisor-arguments ${./tests/project/gen-server/supervisor-arguments.ex} actor StartTree.run"
        "server-supervisor-empty ${./tests/project/gen-server/supervisor-empty.ex} actor StartEmpty.run"
        "server-supervisor-init ${./tests/project/gen-server/supervisor-init.ex} actor StartTree.run"
        "server-startup-exits ${./tests/project/gen-server/startup-exits.ex} actor ExitStart.run"
        "server-initializer-errors ${./tests/project/gen-server/initializer-errors.ex} actor CrashStart.run"
        "server-routing-identity ${./tests/project/gen-server/routing-identity.ex} actor RoutingIdentity.run"
        "server-supervisor-terminate ${./tests/project/gen-server/supervisor-terminate.ex} actor SystemSupervisor.run"
        "server-supervisor-stop ${./tests/project/gen-server/supervisor-stop.ex} actor StopSupervisor.run"
        "server-missing-initializer ${./tests/project/gen-server/missing-initializer.ex} actor AbsentServer.run"
        "server-supervised-identity ${./tests/project/gen-server/supervised-identity.ex} actor SupervisorIdentity.run"
        "server-dispatch-identity ${./tests/project/gen-server/dispatch-identity.ex} actor DispatchIdentity.run"
        "server-callback-identity ${./tests/project/gen-server/callback-identity.ex} actor ServerIdentity.run"
        "server-computed-options ${./tests/project/gen-server/computed-options.ex} actor Children.run"
        "server-address-union ${./tests/project/gen-server/address-union.ex} actor AddressUnion.run"
        "server-invalid-address ${./tests/project/gen-server/invalid-address.ex} actor InvalidAddress.run"
        "server-stop-owner ${./tests/project/gen-server/stop-owner.ex} actor StopOwner.run"
        "server-forwarded-address ${./tests/project/gen-server/forwarded-address.ex} actor AddressClient.run"
        "server-mixed-monitor ${./tests/project/gen-server/mixed-monitor.ex} actor MixedMonitor.run"
        "server-global-forward ${./tests/project/gen-server/global-forward.ex} actor ForwardGlobal.run"
        "server-global-send ${./tests/project/gen-server/global-send.ex} actor GlobalSend.run"
        "server-global-service ${./tests/project/gen-server/global-service.ex} actor GlobalService.run"
        "server-global-keys ${./tests/project/gen-server/global-keys.ex} actor GlobalKeys.run"
        "server-async-via ${./tests/project/gen-server/async-via.ex} actor AsyncVia.run"
        "server-async-invalid ${./tests/project/gen-server/async-invalid.ex} actor GroupLimits.run"
        "server-async-cancel ${./tests/project/gen-server/async-cancel.ex} actor CancelMany.run"
        "server-async-group ${./tests/project/gen-server/async-group.ex} actor GroupClient.run"
        "server-monitor-self ${./tests/project/gen-server/monitor-self.ex} actor MonitorSelf.run"
        "server-async-names ${./tests/project/gen-server/async-names.ex} actor QualifiedRequest.run"
        "server-async-client ${./tests/project/gen-server/async-client.ex} actor AsyncClient.run"
        "server-mixed-reply ${./tests/project/gen-server/mixed-reply.ex} actor MixedReply.run"
        "server-tagged-reply ${./tests/project/gen-server/tagged-reply.ex} actor TaggedReply.run"
        "server-alias-packets ${./tests/project/gen-server/alias-packets.ex} actor AliasPackets.run"
        "server-request-ids ${./tests/project/gen-server/request-ids.ex} actor RequestIds.run"
        "server-supervised-recovery ${./tests/project/gen-server/supervised-recovery.ex} actor RestartTimeout.run"
        "server-supervised-rollback ${./tests/project/gen-server/supervised-rollback.ex} actor Rollback.run"
        "server-supervised-wide ${./tests/project/gen-server/supervised-wide.ex} actor ShutdownLimit.run"
        "server-multi-wait ${./tests/project/gen-server/multi-wait.ex} actor MultiWait.run"
        "server-multi-together ${./tests/project/gen-server/multi-together.ex} actor MultiTogether.run"
        "server-multi-call ${./tests/project/gen-server/multi-call.ex} actor MultiCounter.run"
        "server-abcast ${./tests/project/gen-server/abcast.ex} actor BroadcastCounter.run"
        "server-unavailable ${./tests/project/gen-server/unavailable.ex} actor InactiveService.run"
        "server-claims ${./tests/project/gen-server/claims.ex} actor ClaimService.run"
        "server-named ${./tests/project/gen-server/named.ex} actor NamedServer.run"
        "server-registry-owner ${./tests/project/gen-server/registry-owner.ex} actor DirectoryOwner.run"
        "server-directory-stop ${./tests/project/gen-server/directory-stop.ex} actor StopServer.run"
        "server-registered ${./tests/project/gen-server/registered.ex} actor RegisteredServer.run"
        "server-directory-cast ${./tests/project/gen-server/directory-cast.ex} actor CastServer.run"
        "server-packets ${./tests/project/gen-server/packets.ex} actor RawServer.run"
        "server-mixed-packets ${./tests/project/gen-server/packets.ex} actor RawServer.mixed"
        "server-directory-errors ${./tests/project/gen-server/directory-errors.ex} actor DirectoryErrors.run"
        "server-directory-call ${./tests/project/gen-server/directory-call.ex} actor DirectoryServer.run"
        "server-saved-directory ${./tests/project/gen-server/saved-directory.ex} actor SavedClient.run"
        "server-registry ${./tests/project/gen-server/registry.ex} actor RegistryClient.run"
        "server-via ${./tests/project/gen-server/via.ex} actor ViaClient.run"
        "server-start-monitor ${./tests/project/gen-server/start-monitor.ex} actor WatchClient.run"
        "server-whereis ${./tests/project/gen-server/whereis.ex} actor LookupServer.run"
        "server-init-timeout ${./tests/project/gen-server/init-timeout.ex} actor BlockedInit.run"
        "server-children ${./tests/project/gen-server/children.ex} actor Children.run"
        "server-supervised-restart ${./tests/project/gen-server/supervised-restart.ex} actor Restart.run"
        "server-forwarded-start ${./tests/project/gen-server/forwarded-start.ex} actor ForwardedStart.run"
        "server-forwarded-children ${./tests/project/gen-server/forwarded-children.ex} actor SupRoles.run"
        "server-system-pause ${./tests/project/gen-server/system-pause.ex} actor PauseClient.run"
        "server-system-replace ${./tests/project/gen-server/system-replace.ex} actor ReplaceClient.run"
        "server-system-replace-collision ${./tests/project/gen-server/system-replace-collision.ex} actor Collision.run"
        "server-system-replace-failure ${./tests/project/gen-server/system-replace-failure.ex} actor FailClient.run"
        "server-system-replace-queued ${./tests/project/gen-server/system-replace-queued.ex} actor QueuedReplace.run"
        "server-system-replace-wide ${./tests/project/gen-server/system-replace-wide.ex} actor WidenedReplace.run"
        "server-system-replace-invalid ${./tests/project/gen-server/system-replace-invalid.ex} actor InvalidStateFun.run"
        "server-system-replace-choice ${./tests/project/gen-server/system-replace-choice.ex} actor CallbackChoice.run"
        "server-supervised-policy ${./tests/project/gen-server/supervised-policy.ex} actor RestartPolicy.run"
        "server-supervised-clauses ${./tests/project/gen-server/supervised-clauses.ex} actor RestartPolicy.run"
        "server-system-reference ${./tests/project/gen-server/system-reference.ex} actor IdentityContract.run"
        "server-system-terminate ${./tests/project/gen-server/system-terminate.ex} actor TerminationOrder.run"
        "server-supervised-shutdown ${./tests/project/gen-server/supervised-shutdown.ex} actor ShutdownPolicy.run"
        "server-supervised-targets ${./tests/project/gen-server/supervised-targets.ex} actor RestartPolicy.run"
        "server-supervised-bound ${./tests/project/gen-server/supervised-bound.ex} actor BoundSupervisor.run"
        "server-supervised-forward ${./tests/project/gen-server/supervised-forward.ex} actor ForwardedStart.run"
        "server-supervised-branch ${./tests/project/gen-server/supervised-branch.ex} actor ConditionalStart.run"
        "server-system-state ${./tests/project/gen-server/system-state.ex} actor StateClient.run"
        "server-system-timeout ${./tests/project/gen-server/system-timeout.ex} actor SysInvalid.run"
        "server-system-wide ${./tests/project/gen-server/system-wide.ex} actor WideClient.run"
        "server-actions ${./tests/project/gen-server/actions.ex} actor NativeGenServerActions.main"
        "server-deferred ${./tests/project/gen-server/deferred.ex} actor NativeGenServerRequests.main"
        "server-termination ${./tests/project/gen-server/termination.ex} actor NativeGenServerTermination.main"
        "server-reply-layout ${./tests/project/gen-server/reply-layout.ex} actor GenServerReplyLayout.main"
        "server-counter-actor ${./tests/project/gen-server/defaults.ex} actor Counter.main"
        "quoted-declarations ${./tests/m0/independent-quoted-declarations.ex} native Responder.main"
        "before-compile ${./tests/expander/cases/before-compile.ex} native Client.main"
        "logger-handler-exported-native ${./tests/project/logger-handler-exported/fixture.ex} native NativeLoggerHandlerExports.main"
        "logger-handler-exported-actor ${./tests/project/logger-handler-exported/fixture.ex} actor NativeLoggerHandlerExports.main"
        "registry-parallel ${./tests/project/registry-parallel/dispatch.ex} actor NativeRegistryParallelContract.main"
        "file-sync-actor ${./tests/project/file-sync-descriptors/fixture.ex} actor NativeFileSyncDescriptors.actor"
        "file-sync-raw ${./tests/project/file-sync-descriptors/fixture.ex} native NativeFileSyncDescriptors.raw"
        "bootstrap-application-metadata ${./tests/project/bootstrap-application-metadata/fixture.ex} native NativeBootstrapApplicationMetadata.main"
        "core-applications ${./tests/m0/independent-resources.ex} native NativeCoreResources.main"
        "io-lib-character-lists ${./tests/project/io-lib-character-lists/fixture.ex} native NativeErlangCharacterLists.main"
        "io-lib-format-scan ${./tests/project/io-lib-format-scan/fixture.ex} native NativeErlangFormatScan.main"
        "io-lib-printable-lists ${./tests/project/io-lib-printable-lists/fixture.ex} native NativePrintableLists.main"
        "io-warn-explicit-stacktrace ${./tests/project/io-warn-explicit-stacktrace/fixture.ex} native NativeWarningText.main"
        "exception-explicit-stacktrace ${./tests/project/exception-explicit-stacktrace/fixture.ex} native NativeExplicitStacktrace.main"
        "generator-failure ${./tests/project/generator-failure/fixture.ex} native GeneratorFailure.run"
        "generator-failure-actor ${./tests/project/generator-failure/fixture.ex} actor GeneratorFailure.run"
        "logger-format-otp-report ${./tests/project/logger-format-otp-report/fixture.ex} native NativeLoggerReport.main"
        "macro-atom-spelling ${./tests/project/macro-atom-spelling/fixture.ex} native NativeMacroAtomSpelling.main"
        "string-io-chardata ${./tests/project/string-io-chardata/fixture.ex} actor StringIoChardataOracle.main"
        "string-io-device ${./tests/project/string-io-device/device.ex} actor NativeStringIoDevice.main"
        "string-io-eof-pattern ${./tests/project/string-io-eof-pattern/control.ex} native NativeScanLiteralEof.main"
        "string-io-get-until ${./tests/project/string-io-get-until/get_until.ex} actor NativeStringIoGetUntil.main"
      ];
      projectSourceNative = independentTest "project-source" projectSourceScript
        "rust ${supervisorVariants} ${dynamicFloatShort}/lib ${dynamicRegexPcre2.out}/lib ${pkgs.lib.concatStringsSep " " projectSourceArgs}" ''
          mkdir "$roleReports"
          while read -r name _; do
            cp "$name/source-aliases.json" "$roleReports/$name.json"
            if grep -Ern 'AtomSet|atom_set|source_aliases|config_receiver|receiver_argument|written_receivers' "$name/src"; then
              echo "compiler analysis escaped into generated Rust for $name" >&2
              exit 1
            else
              test "$?" = 1
            fi
          done <${projectSourceManifest}
        '';
      projectSourceManifest = pkgs.writeText "project-source-programs" (pkgs.lib.concatMapStrings (line: line + "\n") projectSourceArgs);
      # This comparison consumes reports after compilation. The compiler
      # and application derivations have no reference to either oracle.
      projectRoleOracle = pkgs.runCommand "exnative-project-role-oracle" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        elixir ${./tests/parser/project_roles.exs} ${projectSourceManifest} ${parserCorpusTests} ${parserAliasOracle}/tests.txt > "$out"
      '';
      projectRoleComparison = pkgs.runCommand "exnative-project-role-comparison" {
        nativeBuildInputs = [ pkgs.jq ];
        passthru = { inherit projectRoleOracle; };
      } ''
        bash ${./tests/parser/project-roles.sh} ${./tests/parser/project-roles.jq} ${projectRoleOracle} ${projectSourceNative.roleReports}
        touch "$out"
      '';
      # Keep the same Elixir compiler and fresh VM per entry. Partition by
      # stable name so a new fixture doesn't invalidate every reference.
      projectSourceOracle =
        let
          nameOf = row: builtins.head (pkgs.lib.splitString " " row);
          names = map nameOf projectSourceArgs;
          group = row: builtins.substring 0 1 (builtins.hashString "sha256" (nameOf row));
          groups = builtins.groupBy group projectSourceArgs;
          reference = key: rows: pkgs.runCommand "exnative-project-source-oracle-${key}" {
            nativeBuildInputs = [ elixir beam.erlang ];
            LC_ALL = "C.UTF-8";
            ERL_FLAGS = "+S 2:2";
          } ''
            bash ${projectSourceScript} oracle ${pkgs.lib.concatStringsSep " " rows}
          '';
          references = pkgs.lib.mapAttrsToList reference groups;
        in assert pkgs.lib.assertMsg (pkgs.lib.allUnique names) "duplicate project source entry";
        pkgs.runCommand "exnative-project-source-oracle" {
          passthru = { inherit references; };
        } ''
          mkdir "$out"
          for group in ${pkgs.lib.concatMapStringsSep " " toString references}; do
            cp -r "$group"/. "$out/"
          done
        '';
      projectSourceComparison = pkgs.runCommand "exnative-project-source-comparison" {
        passthru = { inherit projectSourceOracle; };
      } ''
        diff -ru ${projectSourceOracle} ${projectSourceNative}
        bash ${./tests/m0/check-child-providers.sh} \
          ${./crates/exnative-expander/src/macros} \
          ${./tests/m0/independent-child-providers.txt} ${projectSourceNative}
        touch "$out"
      '';
      registryComparison = applicationFixtures.registry.comparison;
      applicationComparison = pkgs.runCommand "exnative-application-comparison" {} ''
        ${pkgs.lib.concatMapStringsSep "\n" (fixture: "test -f ${fixture.comparison}") (builtins.attrValues applicationFixtures)}
        diff -ru ${applicationOracle} ${independentApplications}
        diff -ru ${erlangOracle} ${independentErlang}
        touch "$out"
      '';
      independentProjects = independentTest "projects" ./tests/m0/independent-projects.sh
        "${independentProjectFixtures} ${./docs/decisions/0011-closed-world-modules.md} ${./tests/m0/independent-handlers.sh} ${./tests/m0/independent-selectors.sh} ${./tests/m0/independent-fetched.sh} ${./tests/m0/independent-destinations.sh} ${./tests/m0/independent-branches.sh} ${./tests/m0/independent-stored.sh} ${./tests/m0/independent-overwrite.sh} ${./tests/m0/independent-positions.sh} ${cliHelpersFor "runtime-logger"}/cli-helpers.sh"
        ''cp forwarded.out "$out"'';
      independentProjectFixtures = pkgs.lib.fileset.toSource {
        root = ./tests;
        fileset = pkgs.lib.fileset.unions [
          ./tests/expander/cases/generated-module.ex
          ./tests/project/simple
          ./tests/m0/computed-project/mix.exs
          ./tests/m0/independent-routing.sh
          ./tests/m0/independent-bit-sizes.sh
          ./tests/m0/positions.ex
          ./tests/m0/positions-copies.ex
          ./tests/m0/positions-saves.ex
          ./tests/m0/independent-position-copies.sh
          ./tests/m0/independent-position-checks.sh
          ./tests/m0/positions-order.ex
          ./tests/m0/positions-writes.ex
          ./tests/m0/independent-observe.sh
          ./tests/m0/independent-calculated.sh
          ./tests/m0/independent-imports.sh
          ./tests/m0/independent-directories.sh
          ./tests/m0/independent-computed-directories.sh
          ./tests/m0/independent-configured-callbacks.sh
          ./tests/m0/independent-callback-updates.sh
          ./tests/m0/independent-callback-maps.sh
          ./tests/m0/independent-callback-insertions.sh
          ./tests/m0/independent-callback-removals.sh
          ./tests/m0/independent-registry-callbacks.sh
          ./tests/m0/independent-registry-projections.sh
          ./tests/m0/independent-closure-receivers.sh
          ./tests/m0/independent-closure-branches.sh
          ./tests/m0/independent-closure-defaults.sh
          ./tests/m0/independent-fetch-callbacks.sh
          ./tests/m0/independent-fetch-snapshots.sh
          ./tests/m0/independent-fetch-defaults.sh
          ./tests/m0/independent-runtime-fetch.sh
          ./tests/m0/independent-on-load.sh
          ./tests/m0/independent-runtime-tools.sh
          ./tests/m0/runtime-tools.ex
          ./tests/m0/independent-read-order.sh
          ./tests/m0/independent-callback-message.sh
          ./tests/m0/independent-config-mailbox.sh
          ./tests/m0/independent-server-control.sh
          ./tests/m0/independent-server-self.sh
          ./tests/m0/independent-config-map-rows.sh
          ./tests/m0/independent-config-pair-rows.sh
          ./tests/m0/independent-config-written-pairs.sh
          ./tests/m0/independent-config-local-pairs.sh
          ./tests/m0/independent-config-mixed.sh
          ./tests/m0/independent-config-refill.sh
          ./tests/m0/independent-config-forwarded.sh
          ./tests/m0/independent-config-scalars.sh
          ./tests/m0/independent-config-absent.sh
          ./tests/m0/independent-config-backup.sh
          ./tests/m0/independent-config-remote.sh
          ./tests/m0/independent-config-incoming.sh
          ./tests/m0/independent-config-projected.sh
          ./tests/m0/independent-config-updates.sh
          ./tests/m0/independent-config-bound.sh
          ./tests/m0/independent-config-present.sh
          ./tests/m0/independent-config-numeric.sh
          ./tests/m0/independent-config-slots.sh
          ./tests/m0/independent-config-entries.sh
          ./tests/m0/independent-config-branches.sh
          ./tests/m0/independent-config-endpoints.sh
          ./tests/project/appenv
          ./tests/project/file-helper-overlay
          ./tests/project/application-startup
          ./tests/project/erlangdep
          ./tests/project/environment-lifecycle
          ./tests/project/actor-caught-stacktrace
          ./tests/project/module-queries.ex
          ./tests/project/application-concurrent
          ./tests/project/logger-app-disabled-default
          ./tests/project/string-atom-seeds/fixture.ex
          ./tests/project/exception-format-mfa/fixture.ex
          ./tests/project/exception-file-location/fixture.ex
          ./tests/project/logger-formatter-default-construction/fixture.ex
          ./tests/project/logger-template-rendering/fixture.ex
          ./tests/project/io-ansi-sequences/fixture.ex
          ./tests/project/logger-application-resource
          ./tests/m0/independent-receivers.ex
          ./tests/m0/independent-use.ex
        ];
      };
      independentEnumerable = independentTest "enumerable" ./tests/m0/independent-enumerable.sh
        "${independentEnumerableFixtures}" ''touch "$out"'';
      independentEnumerableFixtures = pkgs.lib.fileset.toSource {
        root = ./tests;
        fileset = pkgs.lib.fileset.unions [
          ./tests/m6/enumerable-branches.ex
          ./tests/m6/enumerable-mixed-cleanup.ex
          ./tests/m6/enumerable-result.ex
          ./tests/m6/enumerable-take.ex
          ./tests/m6/enumerable-transform.ex
          ./tests/m6/mixed-enumerable.ex
          ./tests/m6/nested-cleanup.ex
          ./tests/m6/protocol-delegate.ex
          ./tests/m6/scoped-enumerable.ex
          ./tests/m6/source-enumerable-range-shadow.ex
          ./tests/m6/source-enumerable-reduce.ex
        ];
      };
      independentFrontend = pkgs.runCommand "exnative-independent-frontend" { } ''
        diff -u ${independentStandalone} ${independentProjects}
        test -f ${applicationComparison}
        test -f ${erlangSourceComparison}
        test -f ${projectSourceComparison}
        test -f ${projectRoleComparison}
        test -f ${independentEnumerable}
        # The installed compiler's closure cannot reveal a VM used to
        # generate its tables. Check both builds, including the labeled CLI.
        printf '%s\n' ${builtins.unsafeDiscardOutputDependency independentCompiler.drvPath} \
          ${builtins.unsafeDiscardOutputDependency (independentCompilerFor true).drvPath} \
          ${builtins.unsafeDiscardOutputDependency labeledCompiler.drvPath} > roots
        # Follow the normal application builds too. Their differential
        # tests use Elixir separately and are deliberately outside roots.
        ${pkgs.lib.concatMapStringsSep "\n" (app:
          "echo ${builtins.unsafeDiscardOutputDependency app.drvPath} >> roots")
          (map (fixture: fixture.native) (builtins.attrValues applicationFixtures)
            ++ pkgs.lib.concatMap (entry: entry.roots) (builtins.attrValues applicationAuditGroups))}
        bash ${./nix/derivation-closure.sh} roots > inputs
        if grep -E '/[a-z0-9]{32}-(elixir|erlang|exnative-windows-amd64-frontend-fixture|exnative-frontend|exnative-compiled-frontend|exnative-(parser(-alias)?|project-(source|role))-oracle|exnative-parser-alias-join-frames|exnative-evaluator-recordings|exnative-expander-recordings)(-|\.)' inputs ${independentClosure}/store-paths; then
          echo "Elixir or Erlang in the independent compiler closure" >&2
          exit 1
        fi
        touch "$out"
      '';
      linuxFrontendFlags = libc: runtime: muslRustFlags ++ [
        "-Lnative=${(validatorFor runtime).out}/lib"
        "-Lnative=${exporterFor libc runtime}/lib"
      ];
      standaloneCompilerFor = labeled: compilerFor {
        inherit labeled;
        triple = target;
        platform = "linux-amd64";
        toolchain = rust;
        independent = true;
        rustflags = linuxFrontendFlags pkgs.pkgsMusl regexPcre2;
      };
      labeledCompiler = standaloneCompilerFor true;
      standaloneCompiler = standaloneCompilerFor false;
      # Run the compiler tests in both configurations without a release
      # build. Each compiler sets library search paths for its own target.
      # Only the independent feature compiles the direct frontend tests.
      compilerTests = base: flags: base.overrideAttrs (old: {
        pname = "exnative-unit-tests";
        buildPhase = "true";
        checkPhase = ''
          cargo test --frozen ${flags} --target ${old.EXN_BUILD_TARGET}
        '';
        installPhase = ''
          mkdir -p "$out"
          printf '%s\n' ${parserSyntax} > "$out/parser-syntax"
        '';
      });
      unitTests = let
        standard = compilerTests mixCompiler "";
        independent = compilerTests independentCompiler "--features independent";
      in pkgs.runCommand "exnative-unit-tests" { } ''
        cmp ${standard}/parser-syntax ${independent}/parser-syntax
        mkdir -p "$out"
        cp ${standard}/parser-syntax "$out/parser-syntax"
      '';
      stringNormalizationConformanceApp = applicationFor ./tests/stdlib/unicode_normalization
        "string_conformance" "NativeStringNormalizationConformance.main/0" bigintGraphemeVendor;
      fileErrorsEvidence = pkgs.runCommand "exnative-file-errors-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir -p "$out" normal/fixture unlinked-beam unlinked-native
        printf 'file bytes' > normal/fixture/data
        (
          cd normal
          timeout 120 elixir -r ${./tests/stdlib/prerequisites/file_errors.ex} \
            -e 'NativeFileErrorsContract.main()' > "$out/normal.beam.out"
          timeout 120 env -i PATH=/unavailable ${fileErrorsApp} \
            > "$out/normal.native.out" 2> "$out/normal.stderr"
        )
        (
          cd unlinked-beam
          timeout 120 elixir -r ${./tests/stdlib/prerequisites/file_errors.ex} \
            -e 'File.rmdir!(File.cwd!()); NativeFileErrorsContract.cwd_error()' > "$out/unlinked.beam.out"
        )
        (
          parent=$PWD
          cd unlinked-native
          rmdir "$parent/unlinked-native"
          timeout 120 env -i PATH=/unavailable ${cwdErrorApp} \
            > "$out/unlinked.native.out" 2> "$out/unlinked.stderr"
        )
        for mode in normal unlinked; do
          diff -u "$out/$mode.beam.out" "$out/$mode.native.out"
          if [[ -s "$out/$mode.stderr" ]]; then
            cat "$out/$mode.stderr"
            exit 1
          fi
        done
        report=${fileErrorsApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.format_error/1") and has("File.cwd!/0") and
          has("File.read!/1") and has("File.read!/2") and has("File.ls!/0") and has("File.ls!/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      listDirectoryEvidence = pkgs.runCommand "exnative-list-directory-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir -p "$out" fixture/with-entries fixture/empty
        cd fixture
        touch with-entries/leaf 'with-entries/café'
        ln -s with-entries link
        ln -s missing broken
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/list_directory.ex} \
          -e 'NativeListDirectoryContract.main()' > "$out/beam.out"
        timeout 120 env -i PATH=/unavailable ${listDirectoryApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        if [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr"
          exit 1
        fi
        report=${listDirectoryApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.list_dir/1") and has("File.ls/0") and has("File.ls/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      filesystemMutationEvidence = pkgs.runCommand "exnative-filesystem-mutation-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" template/container template/café template/target bare
        touch template/data template/container/{file,remove,remove-bang} template/target/leaf
        ln -s target template/link
        ln -s unavailable template/dangling
        cp -a template beam
        cp -a template native
        (cd beam && timeout 120 elixir -r ${./tests/stdlib/prerequisites/filesystem_mutation.ex} \
          -e 'NativeFilesystemMutationContract.main()') > "$out/beam.out"
        (cd native && timeout 120 env -i PATH=/unavailable ${filesystemMutationApp}) \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -r beam native
        test -f native/target/leaf
        test ! -e native/link && test ! -L native/link
        test ! -L native/dangling
        if [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr"
          exit 1
        fi
        (cd bare && timeout 120 env -i ${bareFileMutationApp}) \
          > "$out/bare.stdout" 2> "$out/bare.stderr"
        test ! -s "$out/bare.stdout" && test ! -s "$out/bare.stderr"
        test -d bare/bare
        report=${filesystemMutationApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.make_dir/1") and has("file.del_dir/1") and has("file.delete/1") and
           has("File.mkdir/1") and has("File.mkdir!/1") and has("File.rmdir/1") and
           has("File.rmdir!/1") and has("File.rm/1") and has("File.rm!/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      fileLinksEvidence = pkgs.runCommand "exnative-file-links-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" beam/café native/café bare
        for fixture in beam native; do
          printf 'payload' > "$fixture/source"
          printf 'accent' > "$fixture/café/data"
        done
        (cd beam && timeout 120 elixir -r ${./tests/stdlib/prerequisites/file_links.ex} \
          -e 'NativeFileLinksContract.main()') > "$out/beam.out"
        (cd native && timeout 120 env -i PATH=/unavailable ${fileLinksApp}) \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -r --no-dereference beam native
        test native/source -ef native/raw-hard
        test native/café/data -ef native/public-hard
        test -L native/public-symbolic
        test -L native/dangling && test ! -e native/dangling
        if [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr"
          exit 1
        fi
        cp native/source bare/source
        (cd bare && timeout 120 env -i ${bareCreateLinkApp}) \
          > "$out/bare.stdout" 2> "$out/bare.stderr"
        test ! -s "$out/bare.stdout" && test ! -s "$out/bare.stderr"
        test bare/source -ef bare/bare
        report=${fileLinksApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.make_link/2") and has("file.make_symlink/2") and has("file.read_link/1") and
           has("File.ln/2") and has("File.ln!/2") and has("File.ln_s/2") and has("File.ln_s!/2") and
           has("File.read_link/1") and has("File.read_link!/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      changeDirectoryEvidence = pkgs.runCommand "exnative-change-directory-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" beam/café native/café
        for fixture in beam native; do
          printf 'working-directory' > "$fixture/café/marker"
        done
        (cd beam && timeout 120 elixir -r ${./tests/stdlib/prerequisites/change_directory.ex} \
          -e 'NativeChangeDirectoryContract.main()') > "$out/beam.out"
        (cd native && timeout 120 env -i PATH=/unavailable ${changeDirectoryApp}) \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        if [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr"
          exit 1
        fi
        report=${changeDirectoryApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.set_cwd/1") and has("File.cd/1") and has("File.cd!/1") and has("File.cd!/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      pathWildcardEvidence = pkgs.runCommand "exnative-path-wildcard-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2 +fnu";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir "$out" compiled
        for target in beam native; do
          bash ${./tests/stdlib/prerequisites/path_wildcard_fixture.sh} "$target"
        done
        elixirc -o "$PWD/compiled" ${./tests/stdlib/prerequisites/path_wildcard.ex} \
          2> "$out/beam.compile.stderr"
        compiled="$PWD/compiled"
        (cd beam && timeout 120 elixir -pa "$compiled" -e 'NativePathWildcardContract.main()') \
          > "$out/beam.out" 2> "$out/beam.stderr" || { cat "$out/beam.stderr" >&2; exit 1; }
        (cd native && timeout 120 env -i PATH=/unavailable ${pathWildcardApp}) \
          > "$out/native.out" 2> "$out/native.stderr" || { cat "$out/native.stderr" >&2; exit 1; }
        test ! -s "$out/beam.compile.stderr"
        test ! -s "$out/beam.stderr"
        test ! -s "$out/native.stderr"
        test "$(tail -n 1 "$out/beam.out")" = complete
        diff -u "$out/beam.out" "$out/native.out"
        for workers in 1 4; do
          (cd native && timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${actorPathWildcardApp}) \
            > "$out/actor-$workers.out" 2> "$out/actor-$workers.stderr" || { cat "$out/actor-$workers.stderr" >&2; exit 1; }
          test ! -s "$out/actor-$workers.stderr"
          diff -u "$out/beam.out" "$out/actor-$workers.out"
        done
        (cd native && timeout 120 env -i PATH=/unavailable ${barePathWildcardApp})
        error='** (ArgumentError) cannot execute Path.wildcard/2 for path with null byte, got: <<112, 108, 97, 105, 110, 0, 42>>'
        status=0
        timeout 120 env -i PATH=/unavailable ${nulPathWildcardApp} \
          > "$out/nul.stdout" 2> "$out/nul.stderr" || status=$?
        test "$status" = 1
        test ! -s "$out/nul.stdout"
        grep -Fx "$error" "$out/nul.stderr"
        for report in ${pathWildcardApp.src}/reachability.json ${actorPathWildcardApp.src}/reachability.json; do
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("exnative_bif.wildcard_file_names/2") and has("filelib.safe_relative_path/2")) and
            (.functions | index("Path.wildcard/1") and index("Path.wildcard/2") and index("filelib.wildcard/2") and index("Path.safe_relative/2"))
          ' "$report"
        done
        cp ${pathWildcardApp.src}/reachability.json "$out/reachability.json"
        mkdir "$out/actor"
        cp ${actorPathWildcardApp.src}/reachability.json "$out/actor/reachability.json"
      '';
      fileTypeEvidence = pkgs.runCommand "exnative-file-type-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" fixture/café fixture/subdir
        cd fixture
        touch plain café/data
        mkfifo pipe
        ln -s plain linked-file
        ln -s subdir linked-dir
        ln -s absent dangling
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/file_type.ex} \
          -e 'NativeFileTypeContract.main()' > "$out/beam.out"
        timeout 120 env -i PATH=/unavailable ${fileTypeApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        if [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr"
          exit 1
        fi
        report=${fileTypeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("elixir_utils.read_file_type/1") and has("elixir_utils.read_file_type/2") and
           has("elixir_utils.read_link_type/1") and has("File.regular?/1") and has("File.regular?/2") and
           has("File.dir?/1") and has("File.dir?/2") and has("File.exists?/1") and has("File.exists?/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      copyFileEvidence = pkgs.runCommand "exnative-copy-file-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" beam/{directory,café} native/{directory,café} bare
        for fixture in beam native bare; do
          printf 'abcde\000z' > "$fixture/source"
          printf 'self' > "$fixture/same"
        done
        (cd beam && timeout 120 elixir -r ${./tests/stdlib/prerequisites/copy_file.ex} \
          -e 'NativeCopyFileContract.main()') > "$out/beam.out"
        (cd native && timeout 120 env -i PATH=/unavailable ${copyFileApp}) \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -r beam native
        if [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr"
          exit 1
        fi
        (cd bare && timeout 120 env -i ${bareCopyFileApp}) \
          > "$out/bare.stdout" 2> "$out/bare.stderr"
        test ! -s "$out/bare.stdout" && test ! -s "$out/bare.stderr"
        cmp -- bare/source bare/bare
        report=${copyFileApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.copy/2") and has("file.copy/3") and has("File.copy/2") and
           has("File.copy/3") and has("File.copy!/2") and has("File.copy!/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      renameFileEvidence = pkgs.runCommand "exnative-rename-file-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" beam/{directory,café,full-directory,unmoved-directory} \
          native/{directory,café,full-directory,unmoved-directory} bare
        for fixture in beam native; do
          printf 'payload' > "$fixture/source"
          printf 'previous' > "$fixture/destination"
          printf 'child' > "$fixture/full-directory/leaf"
        done
        printf 'payload' > bare/source
        (cd beam && timeout 120 elixir -r ${./tests/stdlib/prerequisites/rename_file.ex} \
          -e 'NativeRenameFileContract.main()') > "$out/beam.out"
        (cd native && timeout 120 env -i PATH=/unavailable ${renameFileApp}) \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -r beam native
        if [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr"
          exit 1
        fi
        (cd bare && timeout 120 env -i ${bareRenameFileApp}) \
          > "$out/bare.stdout" 2> "$out/bare.stderr"
        test ! -s "$out/bare.stdout" && test ! -s "$out/bare.stderr"
        test ! -e bare/source
        printf 'payload' | cmp - bare/bare
        report=${renameFileApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.rename/2") and has("File.rename/2") and has("File.rename!/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      malformedGraphemeEvidence = quietScriptEvidence {
        name = "malformed-grapheme";
        fixture = ./tests/stdlib/prerequisites/malformed_grapheme.ex;
        entry = "NativeMalformedGraphemeContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${malformedGraphemeApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        status=0
        timeout 120 env -i PATH=/unavailable ${bareMalformedGraphemeApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr" || status=$?
        test "$status" = 1
        test ! -s "$out/bare.stdout"
        grep -F '** (ArgumentError) argument error' "$out/bare.stderr"
        report=${malformedGraphemeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.length/1") and has("String.graphemes/1") and has("String.first/1") and
           has("String.last/1") and has("String.next_grapheme/1") and has("String.next_grapheme_size/1") and
           has("String.reverse/1") and has("String.at/2") and has("String.slice/3") and has("String.split_at/2") and
           has("String.split/2") and has("String.split/3") and has("String.myers_difference/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      jaroSimilarityEvidence = compareReferenceWith {
        environment = { ERL_CRASH_DUMP_SECONDS = 0; };
        copy = reference: ''
          cp ${reference}/beam.out "$out/"
          mapfile -t arguments < ${reference}/inputs
          test "''${#arguments[@]}" = 32258
        '';
      } "jaro-similarity" ''
        words=("")
        last=("")
        for length in 1 2 3 4 5 6; do
          next=()
          for word in "''${last[@]}"; do next+=("$word"a "$word"b); done
          words+=("''${next[@]}")
          last=("''${next[@]}")
        done
        arguments=()
        for left in "''${words[@]}"; do
          for right in "''${words[@]}"; do arguments+=("$left" "$right"); done
        done
        test "''${#arguments[@]}" = 32258
        printf '%s\n' "''${arguments[@]}" > inputs
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/jaro_similarity.ex} \
          -e 'NativeJaroSimilarityContract.main(File.read!("inputs") |> String.split("\n") |> Enum.drop(-1))' \
          > "$out/beam.out"
        cp inputs "$out/"
      '' ''
        timeout 120 env -i PATH=/unavailable ${jaroSimilarityApp} "''${arguments[@]}" \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test "$(wc -l < "$out/beam.out")" = 32319
        test ! -s "$out/native.stderr"
        status=0
        timeout 120 env -i PATH=/unavailable ${bareJaroSimilarityApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr" || status=$?
        test "$status" = 1
        test ! -s "$out/bare.stdout"
        grep -Fx '** (ArgumentError) argument error: <<255, 121>>' "$out/bare.stderr"
        report=${jaroSimilarityApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("string.jaro_similarity/2") and has("String.jaro_distance/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      unicodeCodepointEvidence = compareCorpus "unicode-codepoint" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/unicode_codepoint.ex} \
          -e 'NativeUnicodeCodepointContract.main()' > "$out/beam.out"
        '' ''
        timeout 120 env -i PATH=/unavailable ${unicodeCodepointApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        timeout 120 env -i PATH=/unavailable ${bareUnicodeCodepointApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr"
        test ! -s "$out/bare.stdout" && test ! -s "$out/bare.stderr"
        report=${unicodeCodepointApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("unicode_util.cp/1") and has("String.next_codepoint/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      unicodeFlatCodepointEvidence = compareCorpus "unicode-flat-codepoint" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/unicode_flat_codepoint.ex} \
          -e 'NativeUnicodeFlatCodepointContract.main()' -- "" "é" "" > "$out/beam.out"
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/unicode_improper_codepoint.ex} \
          -e 'NativeUnicodeImproperCodepointContract.main()' > "$out/improper.beam" 2> "$out/improper.beam.stderr"
        test ! -s "$out/improper.beam.stderr"
        '' ''
        timeout 120 env -i PATH=/unavailable ${unicodeFlatCodepointApp} "" "é" "" \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        status=0
        timeout 120 env -i PATH=/unavailable ${bareUnicodeFlatCodepointApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr" || status=$?
        test "$status" = 1
        test ! -s "$out/bare.stdout"
        grep -Fx '** (FunctionClauseError) no function clause matching in :unicode_util.cp/1' "$out/bare.stderr"
        test ! -s "$out/improper.beam.stderr"
        timeout 120 env -i PATH=/unavailable ${unicodeImproperCodepointApp} \
          > "$out/improper.native" 2> "$out/improper.stderr"
        diff -u "$out/improper.beam" "$out/improper.native"
        test ! -s "$out/improper.stderr"
        report=${unicodeFlatCodepointApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("unicode_util.cp/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("unicode_util.cp/1"))
        ' ${unicodeImproperCodepointApp.src}/reachability.json
        mkdir "$out/improper"
        cp ${unicodeImproperCodepointApp.src}/reachability.json "$out/improper/reachability.json"
      '';
      unicodeGraphemeEvidence = compareCorpus "unicode-grapheme" ''
        timeout 120 elixir ${./tests/stdlib/prerequisites/verify_grapheme_data.exs} \
          ${beam.erlang.src}/lib/stdlib/test/unicode_util_SUITE_data/GraphemeBreakTest.txt \
          > "$out/corpus.hex"
        mapfile -t inputs < "$out/corpus.hex"
        test "''${#inputs[@]}" = 1914
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/unicode_grapheme.ex} \
          -e 'NativeUnicodeGraphemeContract.main()' -- "''${inputs[@]}" > "$out/beam.out"
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/unicode_charlist_grapheme.ex} \
          -e 'NativeUnicodeCharlistGraphemeContract.main()' -- "''${inputs[@]}" > "$out/charlist.beam"
        '' ''
        mapfile -t inputs < "$out/corpus.hex"
        test "''${#inputs[@]}" = 1914
        timeout 120 env -i PATH=/unavailable ${unicodeGraphemeApp} "''${inputs[@]}" \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        timeout 120 env -i PATH=/unavailable ${unicodeCharlistGraphemeApp} "''${inputs[@]}" \
          > "$out/charlist.native" 2> "$out/charlist.stderr"
        diff -u "$out/charlist.beam" "$out/charlist.native"
        test ! -s "$out/charlist.stderr"
        status=0
        timeout 120 env -i PATH=/unavailable ${bareUnicodeGraphemeApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr" || status=$?
        test "$status" = 1
        test ! -s "$out/bare.stdout"
        grep -Fx '** (ArgumentError) argument error' "$out/bare.stderr"
        report=${unicodeGraphemeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("unicode_util.gc/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
        charlist_report=${unicodeCharlistGraphemeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("unicode_util.gc/1"))
        ' "$charlist_report"
        mkdir "$out/charlist"
        cp "$charlist_report" "$out/charlist/reachability.json"
      '';
      safeRelativePathEvidence = pkgs.runCommand "exnative-safe-relative-path-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2 +fnu";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir "$out" compiled
        for target in beam native; do
          bash ${./tests/stdlib/prerequisites/safe_relative_fixture.sh} "$PWD/$target"
        done
        elixirc -o "$PWD/compiled" ${./tests/stdlib/prerequisites/safe_relative_path.ex} \
          2> "$out/beam.compile.stderr"
        compiled="$PWD/compiled"
        (cd beam && timeout 120 elixir -pa "$compiled" -e 'NativeSafeRelativePathContract.main()' -- .) \
          > "$out/beam.out" 2> "$out/beam.stderr" || { cat "$out/beam.stderr" >&2; exit 1; }
        (cd native && timeout 120 env -i PATH=/unavailable ${safeRelativePathApp} .) \
          > "$out/native.out" 2> "$out/native.stderr" || { cat "$out/native.stderr" >&2; exit 1; }
        test ! -s "$out/beam.compile.stderr"
        test ! -s "$out/beam.stderr"
        test ! -s "$out/native.stderr"
        test "$(tail -n 1 "$out/beam.out")" = complete
        diff -u "$out/beam.out" "$out/native.out"
        for workers in 1 4; do
          (cd native && timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
            ${actorSafeRelativePathApp} .) > "$out/actor-$workers.out" 2> "$out/actor-$workers.stderr" \
            || { cat "$out/actor-$workers.stderr" >&2; exit 1; }
          test ! -s "$out/actor-$workers.stderr"
          diff -u "$out/beam.out" "$out/actor-$workers.out"
        done
        (cd native && timeout 120 env -i PATH=/unavailable ${bareSafeRelativePathApp}) \
          > "$out/bare.stdout" 2> "$out/bare.stderr"
        test ! -s "$out/bare.stdout"
        test ! -s "$out/bare.stderr"
        for target in native actor; do
          case "$target" in
            native) report=${safeRelativePathApp.src}/reachability.json ;;
            actor) report=${actorSafeRelativePathApp.src}/reachability.json ;;
          esac
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("filelib.safe_relative_path/2")) and
            (.functions | index("Path.safe_relative/1") and index("Path.safe_relative/2") and
              index("Path.safe_relative_to/2"))
          ' "$report"
          cp "$report" "$out/$target.reachability.json"
        done
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("filelib.safe_relative_path/2"))
        ' ${bareSafeRelativePathApp.src}/reachability.json
      '';
      unicodeEmojiTest = pkgs.fetchurl {
        url = "https://www.unicode.org/Public/emoji/16.0/emoji-test.txt";
        hash = "sha256-JPDFNOhs8ULiSWlT6PDkaj5wI5KRHt3NKcbM7YUTlpc=";
      };
      emojiGraphemeApp = applicationFor ./tests/stdlib/unicode_grapheme "emoji_conformance"
        "NativeEmojiGraphemeConformance.main/0" bigintGraphemeVendor;
      unicodeEmojiGraphemeEvidence = compareCorpus "unicode-emoji-grapheme" ''
        mkdir beam
        elixir ${./tests/stdlib/unicode_grapheme/emoji_corpus.exs} ${unicodeEmojiTest} "$out/inputs" > "$out/corpus.txt"
        elixirc -o beam ${./tests/stdlib/unicode_grapheme/emoji_conformance.ex}
        ${progressLimit} 60 2m xargs -r -d '\n' -s 98304 elixir -pa beam \
          -e 'NativeEmojiGraphemeConformance.main()' -- < "$out/inputs" \
          > "$out/beam.out" 2> "$out/beam.stderr" || { cat "$out/beam.stderr" >&2; exit 1; }
        test ! -s "$out/beam.stderr"
        diff -u "$out/inputs" "$out/beam.out"
        '' ''
        timeout 120 xargs -r -d '\n' -s 98304 env -i PATH=/unavailable ${emojiGraphemeApp} \
          < "$out/inputs" > "$out/native.out" 2> "$out/native.stderr" || { cat "$out/native.stderr" >&2; exit 1; }
        test ! -s "$out/beam.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/inputs" "$out/beam.out"
        diff -u "$out/inputs" "$out/native.out"

        timeout 120 env -i PATH=/unavailable ${emojiGraphemeApp} 6162 \
          > "$out/non-cluster.stdout" 2> "$out/non-cluster.stderr"
        test ! -s "$out/non-cluster.stderr"
        printf '%s\n' 'grapheme mismatch for 6162: {false, false, false}' | cmp - "$out/non-cluster.stdout"

        report=${emojiGraphemeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.graphemes/1") and has("String.length/1") and
            has("String.next_grapheme/1") and has("String.next_grapheme_size/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      indicConjunctProperties = pkgs.fetchurl {
        url = "https://www.unicode.org/Public/16.0.0/ucd/DerivedCoreProperties.txt";
        hash = "sha256-OdNRYfKVRJf2ngi9uecBST9Haj0wIi3iACj+2jbB2r0=";
      };
      graphemeRuleApp = applicationFor ./tests/stdlib/unicode_grapheme "rule_conformance"
        "NativeGraphemeRuleConformance.main/0" bigintGraphemeVendor;
      graphemeRuleCorpora = ''"$out" "$out/hangul" "$out/regional" "$out/precedence"'';
      unicodeGraphemeRuleEvidence = compareCorpus "unicode-grapheme-rule" ''
        mkdir "$out/hangul" "$out/regional" "$out/precedence" beam
        elixir ${./tests/stdlib/unicode_grapheme/rule_corpus.exs} ${indicConjunctProperties} \
          ${beam.erlang.src}/lib/stdlib/uc_spec "$out" > "$out/corpus.tsv"
        test "$(wc -l < "$out/inputs")" = 16723
        test "$(wc -l < "$out/spec-differences.tsv")" = 2579
        elixir ${./tests/stdlib/unicode_grapheme/hangul_corpus.exs} \
          ${beam.erlang.src}/lib/stdlib/uc_spec/GraphemeBreakProperty.txt "$out/hangul" > "$out/hangul/corpus.tsv"
        test "$(wc -l < "$out/hangul/inputs")" = 138551
        elixir ${./tests/stdlib/unicode_grapheme/regional_indicator_corpus.exs} \
          ${beam.erlang.src}/lib/stdlib/uc_spec/GraphemeBreakProperty.txt "$out/regional" > "$out/regional/corpus.tsv"
        test "$(wc -l < "$out/regional/inputs")" = 21736
        elixir ${./tests/stdlib/unicode_grapheme/precedence_corpus.exs} \
          ${beam.erlang.src}/lib/stdlib/uc_spec/GraphemeBreakProperty.txt "$out/precedence" > "$out/precedence/corpus.tsv"
        test "$(wc -l < "$out/precedence/inputs")" = 129968
        elixirc -o beam ${./tests/stdlib/unicode_grapheme/rule_conformance.ex}
        for corpus in ${graphemeRuleCorpora}; do
          timeout 120 elixir -pa beam -e 'NativeGraphemeRuleConformance.main()' -- "$corpus/inputs" \
            > "$corpus/beam.tsv" 2> "$corpus/beam.stderr" || { cat "$corpus/beam.stderr" >&2; exit 1; }
          test ! -s "$corpus/beam.stderr"
          diff -u "$corpus/expected.tsv" "$corpus/beam.tsv"
        done
        '' ''
        for corpus in ${graphemeRuleCorpora}; do
          timeout 120 env -i PATH=/unavailable ${graphemeRuleApp} "$corpus/inputs" \
            > "$corpus/native.tsv" 2> "$corpus/native.stderr" || { cat "$corpus/native.stderr" >&2; exit 1; }
          test ! -s "$corpus/beam.stderr"
          test ! -s "$corpus/native.stderr"
          diff -u "$corpus/expected.tsv" "$corpus/beam.tsv"
          diff -u "$corpus/expected.tsv" "$corpus/native.tsv"
        done
        report=${graphemeRuleApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.graphemes/1") and has("String.length/1") and
            has("String.next_grapheme/1") and has("String.next_grapheme_size/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      unicodeTitlecaseEvidence = compareCorpus "unicode-titlecase" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/unicode_titlecase.ex} \
          -e 'NativeUnicodeTitlecaseContract.main()' > "$out/beam.out"
        '' ''
        timeout 120 env -i PATH=/unavailable ${unicodeTitlecaseApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        status=0
        timeout 120 env -i PATH=/unavailable ${bareUnicodeTitlecaseApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr" || status=$?
        test "$status" = 1
        test ! -s "$out/bare.stdout"
        grep -Fx '** (ArgumentError) argument error: <<255, 65, 66, 67>>' "$out/bare.stderr"
        report=${unicodeTitlecaseApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("string.titlecase/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      stringRegexIntegerEvidence = scriptEvidence {
        name = "string-regex-integer";
        fixture = ./tests/stdlib/prerequisites/string_regex_integer.ex;
        entry = "NativeStringRegexIntegerContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${stringRegexIntegerApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        report=${stringRegexIntegerApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.match?/2") and has("String.to_integer/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      pureActorExceptionEvidence = scriptEvidence {
        name = "pure-actor-exception";
        fixture = ./tests/stdlib/prerequisites/pure_actor_exception.ex;
        entry = "NativePureActorExceptionContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS=4 ${pureActorExceptionApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        cmp "$out/beam.out" "$out/native.out"
        cmp "$out/beam.stderr" "$out/native.stderr"
        report=${pureActorExceptionApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.capabilities | has("actors") and has("raise-key-error") and
            has("rescue-exception-struct") and (has("actor-context") | not))' "$report"
        cp "$report" "$out/reachability.json"
      '';
      functionMfaEvidence = scriptEvidence {
        name = "function-mfa";
        fixture = ./tests/stdlib/prerequisites/function_mfa.ex;
        entry = "NativeFunMfaContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        test "$(tail -n 1 "$out/beam.out")" = completed
        timeout 120 env -i PATH=/unavailable ${functionMfaApp} > "$out/native.out" 2> "$out/native.stderr"
        cmp "$out/beam.out" "$out/native.out"
        cmp "$out/beam.stderr" "$out/native.stderr"
        report=${functionMfaApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.fun_info_mfa/1") and has("erlang.fun_info/2") and
            has("Function.info/2") and has("erlang.make_fun/3") and has("Function.capture/3") and
            has("Function.identity/1"))' "$report"
        cp "$report" "$out/reachability.json"
      '';
      posixTimeEvidence = quietScriptEvidence {
        name = "posix-time";
        fixture = ./tests/stdlib/prerequisites/posix_time.ex;
        entry = "NativePosixTimeContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${posixTimeApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        status=0
        timeout 120 env -i PATH=/unavailable ${barePosixTimeApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr" || status=$?
        test "$status" = 1
        test ! -s "$out/bare.stdout"
        grep -Fx '** (ArgumentError) argument error' "$out/bare.stderr"
        report=${posixTimeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.posixtime_to_universaltime/1") and has("erlang.universaltime_to_posixtime/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      calendarUnixEvidence = quietScriptEvidence {
        name = "calendar-unix";
        fixture = ./tests/stdlib/prerequisites/calendar_unix.ex;
        entry = "NativeCalendarUnixContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${calendarUnixApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        report=${calendarUnixApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("Calendar.ISO.from_unix/2") and has("erlang.convert_time_unit/3") and
           has("erlang.posixtime_to_universaltime/1") and has("os.system_time/1") and
           has("erlang.universaltime/0") and has("calendar.universal_time/0"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      localCalendarEvidence =
        let zones = "'UTC0' 'EST5EDT,M3.2.0/2,M11.1.0/2'";
        in compareCorpus "local-calendar" ''
          for zone in ${zones}; do
            prefix="$out/''${zone:0:3}"
            TZ="$zone" timeout 120 elixir -r ${./tests/stdlib/prerequisites/local_calendar.ex} \
              -e 'NativeLocalCalendarContract.main()' > "$prefix.beam.out" 2> "$prefix.beam.stderr"
          done
        '' ''
          for zone in ${zones}; do
            prefix="$out/''${zone:0:3}"
            timeout 120 env -i PATH=/unavailable TZ="$zone" ${localCalendarApp} \
              > "$prefix.native.out" 2> "$prefix.native.stderr"
            test ! -s "$prefix.beam.stderr"
            test ! -s "$prefix.native.stderr"
            test "$(tail -n 1 "$prefix.beam.out")" = completed
            diff -u "$prefix.beam.out" "$prefix.native.out"
          done
          report=${localCalendarApp.src}/reachability.json
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.functions | has("Logger.Formatter.system_time_to_date_time_ms/1") and
              has("Logger.Formatter.system_time_to_date_time_ms/2")) and
            (.adapters | has("erlang.universaltime_to_localtime/1") and has("calendar.system_time_to_local_time/2")) and
            (.dependencies | index("libc") != null)
          ' "$report"
          cp "$report" "$out/reachability.json"
          status=0
          timeout 120 ${independentCompiler}/bin/exn check ${./tests/stdlib/prerequisites/local_calendar.ex} \
            --entry NativeLocalCalendarContract.main/0 --native --platform wasm32-wasip1 --diagnostics json \
            > "$out/wasi.stdout" 2> "$out/wasi.stderr" || status=$?
          test "$status" = 1
          test ! -s "$out/wasi.stdout"
          jq -es 'any(.[]; .code == "EXN-TARGET" and .message == "WASI does not expose the host time zone")' \
            "$out/wasi.stderr"
          for target in mswin-amd64 mswin-arm64; do
            status=0
            timeout 120 ${independentCompiler}/bin/exn check ${./tests/stdlib/prerequisites/local_calendar.ex} \
              --entry NativeLocalCalendarContract.main/0 --native --platform "$target" --diagnostics json \
              > "$out/$target.stdout" 2> "$out/$target.stderr" || status=$?
            test "$status" = 1
            test ! -s "$out/$target.stdout"
            jq -es 'any(.[]; .code == "EXN-TARGET" and
              .message == "Windows local time conversion requires a native time zone adapter")' \
              "$out/$target.stderr"
          done
        '';
      dateTimeConstructionEvidence = compiledEvidence {
        name = "datetime-construction";
        fixture = ./tests/stdlib/prerequisites/datetime_from_naive.ex;
        entry = "NativeDateTimeConstructionContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dateTimeConstructionApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeConstructionApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.new/2") and has("DateTime.new/3") and has("DateTime.new/4") and
            has("DateTime.new!/2") and has("DateTime.new!/3") and has("DateTime.new!/4") and
            has("DateTime.from_naive/2") and has("DateTime.from_naive/3") and
            has("DateTime.from_naive!/2") and has("DateTime.from_naive!/3") and
            has("NativeDateTimeProvider.time_zone_periods_from_wall_datetime/2")) and
          (.adapters | has("exnative_bif.calendar_wall_period/3"))' "$report"
        cp "$report" "$out/reachability.json"
      '';
      dateTimeFromNaiveEvidence = compiledEvidence {
        name = "datetime-from-naive";
        fixture = ./tests/stdlib/prerequisites/datetime_from_naive.ex;
        entry = "NativeDateTimeFromNaiveContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dateTimeFromNaiveApp} > "$out/native.out" 2> "$out/native.stderr"
        cmp "$out/beam.out" "$out/native.out"
        cmp "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeFromNaiveApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.from_naive/3") and has("NaiveDateTime.add/2") and has("NaiveDateTime.add/3")) and
          (.adapters | has("maps.update/3") and has("erlang.posixtime_to_universaltime/1") and
            has("erlang.universaltime_to_posixtime/1") and has("erlang.convert_time_unit/3"))' "$report"
        cp "$report" "$out/reachability.json"
      '';
      systemTimeNormalizationEvidence = pkgs.runCommand "exnative-system-time-normalization-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam"
        timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/system_time_normalization.ex}
        timeout 120 elixir -pa "$out/beam" -e 'NativeSystemTimeNormalizationContract.main()' \
          > "$out/beam.out" 2> "$out/beam.stderr"
        test "$(tail -n 1 "$out/beam.out")" = completed
        timeout 120 env -i PATH=/unavailable ${systemTimeNormalizationApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        # BEAM attaches source stack frames to warning headers.
        sed -n '/^warning: /p' "$out/beam.stderr" > "$out/beam.warnings"
        test "$(wc -l < "$out/beam.warnings")" = 27
        diff -u "$out/beam.warnings" "$out/native.stderr"
        report=${systemTimeNormalizationApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("System.convert_time_unit/3") and has("System.monotonic_time/1") and
            has("System.system_time/1") and has("System.os_time/1") and
            has("erlang.convert_time_unit/3") and has("erlang.monotonic_time/1") and
            has("erlang.system_time/1") and has("os.system_time/1") and
            has("exnative_bif.deprecated_time_unit/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
        timeout 120 elixir -pa "$out/beam" -e 'NativeSystemTimeNormalizationContract.actors()' \
          > "$out/actor.beam.out" 2> "$out/actor.beam.stderr"
        test "$(tail -n 1 "$out/actor.beam.out")" = completed
        sed -n '/^warning: /p' "$out/actor.beam.stderr" > "$out/actor.beam.warnings"
        test "$(wc -l < "$out/actor.beam.warnings")" = 1
        for workers in 1 2 4; do
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${actorTimeNormalizationApp} \
            > "$out/actor-$workers.native.out" 2> "$out/actor-$workers.native.stderr"
          diff -u "$out/actor.beam.out" "$out/actor-$workers.native.out"
          diff -u "$out/actor.beam.warnings" "$out/actor-$workers.native.stderr"
        done
        actor_report=${actorTimeNormalizationApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("System.convert_time_unit/3") and has("exnative_bif.deprecated_time_unit/2"))' "$actor_report"
        cp "$actor_report" "$out/actor-reachability.json"
      '';
      erlangTimeOffsetEvidence = pkgs.runCommand "exnative-erlang-time-offset-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq rust ];
        EXN_VM_CLOCK_SOURCE = ./crates/exnative-cli/src/runtime/vm_clock.rs;
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam"
        rustc --edition=2024 -D warnings --test ${./tests/stdlib/prerequisites/clock_offset_model.rs} -o model
        ./model > "$out/clock-model.out"
        timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/time_offset.ex}
        timeout 120 elixir -pa "$out/beam" -e 'NativeTimeOffsetContract.main()' \
          > "$out/beam.out" 2> "$out/beam.stderr"
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        test "$(head -n 2 "$out/beam.out" | sort -u)" = '{true, true}'
        if grep -Fq false "$out/beam.out"; then
          cat "$out/beam.out" >&2
          exit 1
        fi
        timeout 120 env -i PATH=/unavailable ${erlangTimeOffsetApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${erlangTimeOffsetApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("System.time_offset/1") and has("erlang.time_offset/0") and
            has("erlang.time_offset/1") and has("erlang.system_time/0")) and
          (.capabilities | has("vm-clock"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      erlangClockArgumentsEvidence = pkgs.runCommand "exnative-erlang-clock-arguments-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam"
        timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/clock_arguments.ex}
        timeout 120 elixir -pa "$out/beam" -e 'NativeClockArgumentContract.main()' \
          > "$out/beam.out" 2> "$out/beam.stderr"
        test "$(tail -n 1 "$out/beam.out")" = completed
        timeout 120 env -i PATH=/unavailable ${erlangClockArgumentsApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        sed -n '/^warning: /p' "$out/beam.stderr" > "$out/beam.warnings"
        test "$(wc -l < "$out/beam.warnings")" = 1
        diff -u "$out/beam.warnings" "$out/native.stderr"
        report=${erlangClockArgumentsApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.convert_time_unit/3") and has("System.convert_time_unit/3") and
            has("erlang.time_offset/1"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      calendarConfigurationEvidence = compiledEvidence {
        name = "calendar-configuration";
        fixture = ./tests/stdlib/prerequisites/calendar_configuration.ex;
        entry = "NativeCalendarConfigurationContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarConfigurationApp} > "$out/native.out" 2> "$out/native.stderr"
        cmp "$out/beam.out" "$out/native.out"
        cmp "$out/beam.stderr" "$out/native.stderr"
        report=${calendarConfigurationApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.get_time_zone_database/0") and has("Calendar.put_time_zone_database/1")) and
          (.adapters | has("application.get_env/2") and has("Application.fetch_env!/2") and
            has("Application.put_env/3") and has("Application.delete_env/2"))' "$report"
        cp "$report" "$out/reachability.json"
      '';
      configuredDateTimeEvidence = compiledEvidence {
        name = "datetime-configured-provider";
        fixture = ./tests/stdlib/prerequisites/datetime_configured_provider.ex;
        entry = "NativeConfiguredDateTimeContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${configuredDateTimeApp} > "$out/native.out" 2> "$out/native.stderr"
        cmp "$out/beam.out" "$out/native.out"
        cmp "$out/beam.stderr" "$out/native.stderr"
        report=${configuredDateTimeApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.from_naive/2") and has("Calendar.get_time_zone_database/0") and
            has("NativeOffsetDatabase.time_zone_periods_from_wall_datetime/2") and
            has("NativeMissingPeriodDatabase.time_zone_periods_from_wall_datetime/2")) and
          (.adapters | has("exnative_bif.calendar_wall_period/3") and has("Application.fetch_env!/2"))' "$report"
        cp "$report" "$out/reachability.json"
      '';
      calendarISODaysEvidence = compiledEvidence {
        name = "calendar-iso-days";
        fixture = ./tests/stdlib/prerequisites/calendar_iso_days.ex;
        entry = "NativeCalendarISODaysContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarISODaysApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarISODaysApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.ISO.naive_datetime_to_iso_days/7") and
            has("Calendar.ISO.naive_datetime_from_iso_days/1") and has("Calendar.ISO.date_to_iso_days/3") and
            has("Calendar.ISO.date_from_iso_days/1") and has("Calendar.ISO.time_to_day_fraction/4") and
            has("Calendar.ISO.time_from_day_fraction/1") and has("Calendar.ISO.days_in_month/2") and
            has("Calendar.ISO.day_rollover_relative_to_midnight_utc/0")) and
          (.adapters | has("erlang.posixtime_to_universaltime/1") and has("erlang.universaltime_to_posixtime/1"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      calendarCompatibilityEvidence = compiledEvidence {
        name = "calendar-compatibility";
        fixture = ./tests/stdlib/prerequisites/calendar_compatibility.ex;
        entry = "NativeCalendarCompatibilityContract.main";
        extra = ''
          beam_status=0
          timeout 120 elixir -pa "$out/beam" -e 'NativeCalendarCompatibilityContract.missing_rollover()' \
            > "$out/missing.beam.out" 2> "$out/missing.beam.stderr" || beam_status=$?
          test "$beam_status" = 1
        '';
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarCompatibilityApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        native_status=0
        timeout 120 env -i PATH=/unavailable ${missingCalendarRolloverApp} \
          > "$out/missing.native.out" 2> "$out/missing.native.stderr" || native_status=$?
        test "$native_status" = 1
        diff -u "$out/missing.beam.out" "$out/missing.native.out"
        head -n 1 "$out/missing.beam.stderr" > "$out/missing.beam.error"
        head -n 1 "$out/missing.native.stderr" > "$out/missing.native.error"
        diff -u "$out/missing.beam.error" "$out/missing.native.error"
        report=${calendarCompatibilityApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.compatible_calendars?/2") and
            has("Calendar.ISO.day_rollover_relative_to_midnight_utc/0") and
            has("NativeMidnightCalendar.day_rollover_relative_to_midnight_utc/0") and
            has("NativeNoonCalendar.day_rollover_relative_to_midnight_utc/0") and
            has("NativeOtherFractionCalendar.day_rollover_relative_to_midnight_utc/0")) and
          (.adapters | has("exnative_bif.calendar_day_rollover/1"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
        missing_report=${missingCalendarRolloverApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("exnative_bif.calendar_day_rollover/1"))' "$missing_report"
        cp "$missing_report" "$out/missing-reachability.json"
      '';
      nonISODateTimeEvidence = compiledEvidence {
        name = "datetime-non-iso";
        fixture = ./tests/stdlib/prerequisites/datetime_non_iso.ex;
        entry = "NativeNonISODateTimeContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${nonISODateTimeApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${nonISODateTimeApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.from_naive/3") and has("DateTime.convert/2") and has("NaiveDateTime.convert/2") and
            has("NativeEraOffsetCalendar.naive_datetime_to_iso_days/7") and
            has("NativeEraOffsetCalendar.naive_datetime_from_iso_days/1") and
            has("Calendar.ISO.naive_datetime_to_iso_days/7") and has("Calendar.ISO.naive_datetime_from_iso_days/1")) and
          (.adapters | has("exnative_bif.calendar_to_iso_days/8") and has("exnative_bif.calendar_from_iso_days/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      dateTimeUnixEvidence = compiledEvidence {
        name = "datetime-unix";
        fixture = ./tests/stdlib/prerequisites/datetime_unix.ex;
        entry = "NativeDateTimeUnixContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dateTimeUnixApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeUnixApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.from_unix/1") and has("DateTime.from_unix/2") and
            has("DateTime.from_unix/3") and has("DateTime.from_unix!/1") and has("DateTime.from_unix!/2") and
            has("DateTime.from_unix!/3") and has("DateTime.to_unix/1") and has("DateTime.to_unix/2") and
            has("Calendar.ISO.iso_days_to_unit/2")) and
          (.adapters | has("System.convert_time_unit/3") and has("erlang.convert_time_unit/3") and
            has("erlang.posixtime_to_universaltime/1"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      dateTimeShiftZoneEvidence = compiledEvidence {
        name = "datetime-shift-zone";
        fixture = ./tests/stdlib/prerequisites/datetime_shift_zone.ex;
        entry = "NativeDateTimeShiftZoneContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dateTimeShiftZoneApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeShiftZoneApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.shift_zone/2") and has("DateTime.shift_zone/3") and
            has("Calendar.get_time_zone_database/0") and has("Calendar.ISO.add_day_fraction_to_iso_days/3") and
            has("Integer.gcd/2") and has("NativeUTCPeriodDatabase.time_zone_period_from_utc_iso_days/2") and
            has("NativeHalfSecondCalendar.naive_datetime_from_iso_days/1")) and
          (.adapters | has("exnative_bif.calendar_utc_period/3") and has("exnative_bif.calendar_to_iso_days/8") and
            has("exnative_bif.calendar_from_iso_days/2") and has("Application.fetch_env!/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      dateGregorianOperationsEvidence = compiledEvidence {
        name = "date-gregorian-operations";
        fixture = ./tests/stdlib/prerequisites/date_gregorian_operations.ex;
        entry = "NativeDateGregorianContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dateGregorianOperationsApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateGregorianOperationsApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Date.new/3") and has("Date.new/4") and has("Date.new!/3") and has("Date.new!/4") and
            has("Date.compare/2") and has("Date.before?/2") and has("Date.after?/2") and
            has("Date.add/2") and has("Date.diff/2") and has("Date.convert/2") and has("Date.convert!/2") and
            has("Date.to_iso_days/1") and has("Date.to_string/1") and
            has("Calendar.ISO.shift_days/2") and has("Calendar.ISO.date_to_string/3") and
            has("Calendar.ISO.date_to_string/4") and has("Calendar.ISO.valid_date?/3")) and
          (.adapters | has("erlang.posixtime_to_universaltime/1") and has("erlang.universaltime_to_posixtime/1") and
            has("exnative_bif.calendar_valid_date/4") and has("exnative_bif.calendar_date_to_string/4"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      calendarISOTextEvidence = compiledEvidence {
        warning = "incompatible types given to Calendar.ISO.parse_date/1";
        name = "calendar-iso-text";
        fixture = ./tests/stdlib/prerequisites/calendar_iso_text.ex;
        entry = "NativeCalendarISOTextContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarISOTextApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarISOTextApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.ISO.parse_date/1") and has("Calendar.ISO.parse_date/2") and
            has("Calendar.ISO.parse_time/1") and has("Calendar.ISO.parse_time/2") and
            has("Calendar.ISO.time_to_string/4") and has("Calendar.ISO.time_to_string/5") and
            has("Date.from_iso8601/1") and has("Date.from_iso8601/2") and
            has("Date.from_iso8601!/1") and has("Date.from_iso8601!/2") and
            has("Date.to_iso8601/1") and has("Date.to_iso8601/2") and
            has("Time.from_iso8601/1") and has("Time.from_iso8601/2") and
            has("Time.from_iso8601!/1") and has("Time.from_iso8601!/2") and
            has("Time.to_iso8601/1") and has("Time.to_iso8601/2") and
            has("NativeISOTextClock.time_from_day_fraction/1") and
            has("NativeISOTextClock.time_to_day_fraction/4") and
            has("NativeISOTextEra.naive_datetime_to_iso_days/7") and
            has("NativeISOTextEra.naive_datetime_from_iso_days/1"))' "$report" || {
              jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
              exit 1
            }
        cp "$report" "$out/reachability.json"
      '';
      dateTimeISOTextEvidence = compiledEvidence {
        name = "datetime-iso-text";
        fixture = ./tests/stdlib/prerequisites/datetime_iso_text.ex;
        entry = "NativeDateTimeISOTextContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dateTimeISOTextApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeISOTextApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.ISO.parse_naive_datetime/1") and has("Calendar.ISO.parse_naive_datetime/2") and
            has("Calendar.ISO.parse_utc_datetime/1") and has("Calendar.ISO.parse_utc_datetime/2") and
            has("Calendar.ISO.shift_days/2") and
            has("NaiveDateTime.from_iso8601/1") and has("NaiveDateTime.from_iso8601/2") and
            has("NaiveDateTime.from_iso8601!/1") and has("NaiveDateTime.from_iso8601!/2") and
            has("DateTime.from_iso8601/1") and has("DateTime.from_iso8601/2") and has("DateTime.from_iso8601/3") and
            has("NativeDateTimeTextEra.naive_datetime_from_iso_days/1")) and
          (.adapters | has("erlang.posixtime_to_universaltime/1") and has("erlang.universaltime_to_posixtime/1"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      dateTimeISOOutputEvidence = compiledEvidence {
        name = "datetime-iso-output";
        fixture = ./tests/stdlib/prerequisites/datetime_iso_output.ex;
        entry = "NativeDateTimeISOOutputContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dateTimeISOOutputApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeISOOutputApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.to_iso8601/1") and has("DateTime.to_iso8601/2") and
            has("DateTime.to_iso8601/3") and has("DateTime.convert!/2") and
            has("NaiveDateTime.to_iso8601/1") and has("NaiveDateTime.to_iso8601/2") and
            has("NativeISOOutputEra.naive_datetime_from_iso_days/1") and
            has("NativeISOOutputNoon.datetime_to_string/11")) and
          (.adapters | has("erlang.posixtime_to_universaltime/1") and has("erlang.universaltime_to_posixtime/1"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      calendarISOIodataEvidence = compiledEvidence {
        name = "calendar-iso-iodata";
        fixture = ./tests/stdlib/prerequisites/calendar_iso_iodata.ex;
        entry = "NativeCalendarISOIodataContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarISOIodataApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarISOIodataApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.ISO.date_to_iodata/3") and has("Calendar.ISO.date_to_iodata/4") and
            has("Calendar.ISO.time_to_iodata/4") and has("Calendar.ISO.time_to_iodata/5") and
            has("Calendar.ISO.naive_datetime_to_iodata/7") and has("Calendar.ISO.naive_datetime_to_iodata/8") and
            has("Calendar.ISO.datetime_to_iodata/11") and has("Calendar.ISO.datetime_to_iodata/12")) and
          (.adapters | has("IO.iodata_to_binary/1") and has("erlang.iolist_size/1") and has("erlang.is_map_key/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      gregorianEpochEvidence = compiledEvidence {
        name = "gregorian-epoch";
        fixture = ./tests/stdlib/prerequisites/gregorian_epoch_conversions.ex;
        entry = "NativeGregorianEpochContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${gregorianEpochApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${gregorianEpochApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Date.from_gregorian_days/1") and has("Date.from_gregorian_days/2") and
            has("Date.to_gregorian_days/1") and has("DateTime.from_gregorian_seconds/1") and
            has("DateTime.from_gregorian_seconds/2") and has("DateTime.from_gregorian_seconds/3") and
            has("DateTime.to_gregorian_seconds/1") and has("NaiveDateTime.from_gregorian_seconds/1") and
            has("NaiveDateTime.from_gregorian_seconds/2") and has("NaiveDateTime.from_gregorian_seconds/3") and
            has("NaiveDateTime.to_gregorian_seconds/1") and
            has("NativeGregorianTrace.naive_datetime_from_iso_days/1") and
            has("NativeGregorianNegativeFraction.naive_datetime_to_iso_days/7")) and
          (.adapters | has("erlang.posixtime_to_universaltime/1") and has("erlang.universaltime_to_posixtime/1") and
            has("exnative_bif.calendar_from_iso_days/2") and has("exnative_bif.calendar_to_iso_days/8"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      calendarErlangTuplesEvidence = compiledEvidence {
        name = "calendar-erlang-tuples";
        fixture = ./tests/stdlib/prerequisites/calendar_erlang_tuples.ex;
        entry = "NativeCalendarErlangTuplesContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarErlangTuplesApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarErlangTuplesApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.ISO.valid_time?/4") and has("Date.from_erl/1") and has("Date.from_erl/2") and
            has("Date.from_erl!/1") and has("Date.from_erl!/2") and has("Date.to_erl/1") and
            has("Time.new/3") and has("Time.new/4") and has("Time.new/5") and
            has("Time.new!/3") and has("Time.new!/4") and has("Time.new!/5") and
            has("Time.from_erl/1") and has("Time.from_erl/2") and has("Time.from_erl/3") and
            has("Time.from_erl!/1") and has("Time.from_erl!/2") and has("Time.from_erl!/3") and
            has("Time.to_erl/1") and has("Time.to_string/1") and
            has("NativeTupleClock.valid_time?/4") and has("NativeTupleClock.time_to_string/4")) and
          (.adapters | has("exnative_bif.calendar_valid_time/5") and has("exnative_bif.calendar_time_to_string/5"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      naiveErlangTuplesEvidence = compiledEvidence {
        name = "naive-erlang-tuples";
        fixture = ./tests/stdlib/prerequisites/naive_erlang_tuples.ex;
        entry = "NativeNaiveErlangTuplesContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${naiveErlangTuplesApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${naiveErlangTuplesApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("NaiveDateTime.new/2") and has("NaiveDateTime.new/6") and
            has("NaiveDateTime.new/7") and has("NaiveDateTime.new/8") and has("NaiveDateTime.new!/2") and
            has("NaiveDateTime.new!/6") and has("NaiveDateTime.new!/7") and has("NaiveDateTime.new!/8") and
            has("NaiveDateTime.from_erl/1") and has("NaiveDateTime.from_erl/2") and has("NaiveDateTime.from_erl/3") and
            has("NaiveDateTime.from_erl!/1") and has("NaiveDateTime.from_erl!/2") and has("NaiveDateTime.from_erl!/3") and
            has("NaiveDateTime.to_erl/1") and has("NativeNaiveTuplePolicy.valid_date?/3") and
            has("NativeNaiveTuplePolicy.valid_time?/4")) and
          (.adapters | has("exnative_bif.calendar_valid_date/4") and has("exnative_bif.calendar_valid_time/5") and
            has("exnative_bif.calendar_to_iso_days/8") and has("exnative_bif.calendar_from_iso_days/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      calendarUTCProjectionsEvidence = pkgs.runCommand "exnative-calendar-utc-projections-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam"
        timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/calendar_utc_projections.ex}
        timeout 120 elixir -pa "$out/beam" -e 'NativeCalendarUTCProjectionsContract.main()' \
          > "$out/beam.out" 2> "$out/beam.stderr"
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarUTCProjectionsApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarUTCProjectionsApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Date.utc_today/0") and has("Date.utc_today/1") and
            has("Time.utc_now/0") and has("Time.utc_now/1") and has("Time.utc_now/2") and
            has("NaiveDateTime.utc_now/0") and has("NaiveDateTime.utc_now/1") and has("NaiveDateTime.utc_now/2") and
            has("NaiveDateTime.to_date/1") and has("NaiveDateTime.to_time/1") and
            has("DateTime.to_naive/1") and has("DateTime.to_date/1") and has("DateTime.to_time/1") and
            has("NativeUTCProjectionCalendar.naive_datetime_from_iso_days/1") and
            has("NativeUTCProjectionCalendar.time_from_day_fraction/1")) and
          (.adapters | has("os.system_time/1") and has("erlang.posixtime_to_universaltime/1") and
            has("exnative_bif.calendar_from_iso_days/2") and has("exnative_bif.calendar_time_from_day_fraction/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      calendarStrftimeEvidence = compiledEvidence {
        name = "calendar-strftime";
        fixture = ./tests/stdlib/prerequisites/calendar_strftime.ex;
        entry = "NativeCalendarStrftimeContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarStrftimeApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarStrftimeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.strftime/2") and has("Calendar.strftime/3") and
            has("Date.day_of_week/1") and has("Date.day_of_year/1") and has("Date.quarter_of_year/1") and
            has("DateTime.shift_zone!/2") and has("NaiveDateTime.diff/2") and
            has("FunctionClauseError.message/1")) and
          (.adapters | has("String.next_grapheme/1") and
            has("erlang.convert_time_unit/3") and has("erlang.universaltime_to_posixtime/1")) and
          (.adapters["Integer.to_string/1"] | (type == "array") and
            (index("ExNative.Native.CalendarStrftime.render/6") != null))' "$report" || {
          jq '{original, original_macro_expansions, unmeasured_macro_functions, adapters}' "$report" >&2
          exit 1
        }
        cp "$report" "$out/reachability.json"
      '';
      rawFileEvidence = pkgs.runCommand "exnative-raw-file-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam" "$PWD/home" "$PWD/runtime"
        export HOME="$PWD/home" XDG_CONFIG_HOME="$PWD/home/config" XDG_DATA_HOME="$PWD/home/data"
        export XDG_CACHE_HOME="$PWD/home/cache" XDG_STATE_HOME="$PWD/home/state" XDG_RUNTIME_DIR="$PWD/runtime"
        ERL_FLAGS="+S 2:2 -no_dot_erlang" timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/raw_file_handle.ex}
        compare() {
          local name="$1" entry="$2" workers="$3" app="$4" completion="$5"
          mkdir "$name-beam" "$name-native"
          (cd "$name-beam"; ERL_FLAGS="+S $workers:$workers -no_dot_erlang" timeout 120 elixir \
            -pa "$out/beam" -e "NativeRawFileHandleContract.$entry()") > "$out/$name.beam" 2> "$out/$name.beam.stderr"
          (cd "$name-native"; timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$app") \
            > "$out/$name.native" 2> "$out/$name.native.stderr"
          test "$(tail -n1 "$out/$name.beam")" = "$completion"
          test ! -s "$out/$name.beam.stderr"
          diff -u "$out/$name.beam" "$out/$name.native"
          diff -u "$out/$name.beam.stderr" "$out/$name.native.stderr"
        }
        compare native main 2 ${rawFileApp} "completed"
        for workers in 1 4; do
          compare "actor-$workers" actor "$workers" ${rawFileActor} "actor completed"
        done
        mkdir "$out/actor"
        cp ${rawFileApp.src}/reachability.json "$out/reachability.json"
        cp ${rawFileActor.src}/reachability.json "$out/actor/reachability.json"
        for report in "$out/reachability.json" "$out/actor/reachability.json"; do
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("file.open/2") and has("file.close/1") and has("file.read/2") and
              has("file.pread/3") and has("file.write/2") and has("file.position/2") and
              has("file.read_line/1")) and
            (.functions | has("ExNative.Native.BinaryDevice.write_raw_device/2"))
          ' "$report"
        done
      '';
      dynamicFileModesEvidence = pkgs.runCommand "exnative-dynamic-file-modes-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam" "$PWD/home" "$PWD/runtime"
        export HOME="$PWD/home" XDG_CONFIG_HOME="$PWD/home/config" XDG_DATA_HOME="$PWD/home/data"
        export XDG_CACHE_HOME="$PWD/home/cache" XDG_STATE_HOME="$PWD/home/state" XDG_RUNTIME_DIR="$PWD/runtime"
        ERL_FLAGS="+S 2:2 -no_dot_erlang" timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/dynamic_file_modes.ex}
        for workers in 1 4; do
          mkdir "$workers-beam" "$workers-native"
          (cd "$workers-beam"; ERL_FLAGS="+S $workers:$workers -no_dot_erlang" timeout 120 elixir \
            -pa "$out/beam" -e 'NativeDynamicFileModes.main()') > "$out/$workers.beam" 2> "$out/$workers.beam.stderr"
          (cd "$workers-native"; timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${dynamicFileModesApp}) \
            > "$out/$workers.native" 2> "$out/$workers.native.stderr"
          test "$(tail -n1 "$out/$workers.beam")" = completed
          test ! -s "$out/$workers.beam.stderr"
          diff -u "$out/$workers.beam" "$out/$workers.native"
          diff -u "$out/$workers.beam.stderr" "$out/$workers.native.stderr"
        done
        diff -u "$out/1.native" "$out/4.native"
        cp ${dynamicFileModesApp.src}/reachability.json "$out/reachability.json"
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("exnative_bif.cooked_file_descriptor/3") and has("exnative_bif.raw_binary_file_descriptor/3") and
           has("exnative_bif.raw_list_file_descriptor/3") and
            has("file.open/2") and has("file.close/1") and has("file.position/2") and has("file.pread/3") and
            has("file.read/2") and has("file.read_line/1") and has("file.write/2"))
        ' "$out/reachability.json"
      '';
      actorExceptionMessageEvidence = compareCorpusWith null "actor-exception-message" ''
        mkdir -p "$out/beam"
        ERL_FLAGS="+S 2:2 -no_dot_erlang" timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/actor_exception_message_failure.ex}
        for workers in 1 4; do
          ERL_FLAGS="+S $workers:$workers -no_dot_erlang" timeout 120 elixir -pa "$out/beam" \
            -e 'NativeActorExceptionMessageFailure.main()' > "$out/$workers.beam" 2> "$out/$workers.beam.stderr"
        done
      '' ''
        for workers in 1 4; do
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${actorExceptionMessageApp} \
            > "$out/$workers.native" 2> "$out/$workers.native.stderr"
          test "$(tail -n1 "$out/$workers.beam")" = completed
          test ! -s "$out/$workers.beam.stderr"
          diff -u "$out/$workers.beam" "$out/$workers.native"
          diff -u "$out/$workers.beam.stderr" "$out/$workers.native.stderr"
        done
        diff -u "$out/1.native" "$out/4.native"
        cp ${actorExceptionMessageApp.src}/reachability.json "$out/reachability.json"
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("ActorMessageFailure.message/1"))' "$out/reachability.json"
      '';
      cookedFileEvidence = pkgs.runCommand "exnative-cooked-file-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam" "$PWD/home" "$PWD/runtime"
        export HOME="$PWD/home" XDG_CONFIG_HOME="$PWD/home/config" XDG_DATA_HOME="$PWD/home/data"
        export XDG_CACHE_HOME="$PWD/home/cache" XDG_STATE_HOME="$PWD/home/state" XDG_RUNTIME_DIR="$PWD/runtime"
        ERL_FLAGS="+S 2:2 -no_dot_erlang" timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/cooked_file_device.ex}
        for workers in 1 4; do
          mkdir "$workers-beam" "$workers-native"
          (cd "$workers-beam"; ERL_FLAGS="+S $workers:$workers -no_dot_erlang" timeout 120 elixir \
            -pa "$out/beam" -e 'NativeCookedFileProtocolOracle.main()') > "$out/$workers.beam" 2> "$out/$workers.beam.stderr"
          (cd "$workers-native"; timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${cookedFileActor}) \
            > "$out/$workers.native" 2> "$out/$workers.native.stderr"
          test "$(tail -n1 "$out/$workers.beam")" = completed
          test ! -s "$out/$workers.beam.stderr"
          diff -u "$out/$workers.beam" "$out/$workers.native"
          diff -u "$out/$workers.beam.stderr" "$out/$workers.native.stderr"
        done
        diff -u "$out/1.native" "$out/4.native"
        for workers in 1 4; do
          mkdir "$workers-io-beam" "$workers-io-native"
          (cd "$workers-io-beam"; ERL_FLAGS="+S $workers:$workers -no_dot_erlang" timeout 120 elixir \
            -pa "$out/beam" -e 'NativeCookedFileProtocolOracle.io_before_open()') > "$out/$workers.io.beam" 2> "$out/$workers.io.beam.stderr"
          (cd "$workers-io-native"; timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${cookedFileIoBeforeOpenActor}) \
            > "$out/$workers.io.native" 2> "$out/$workers.io.native.stderr"
          test "$(tail -n1 "$out/$workers.io.beam")" = ok
          test ! -s "$out/$workers.io.beam.stderr"
          diff -u "$out/$workers.io.beam" "$out/$workers.io.native"
          diff -u "$out/$workers.io.beam.stderr" "$out/$workers.io.native.stderr"
        done
        diff -u "$out/1.io.native" "$out/4.io.native"
        cp ${cookedFileActor.src}/reachability.json "$out/reachability.json"
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("ExNative.Native.CookedFile.open/2") and has("ExNative.Native.IoRequest.file/2")) and
          (.adapters | has("exnative_bif.cooked_file_descriptor/3") and has("exnative_bif.cooked_file_read_utf8/2") and
            has("file.open/2") and has("file.close/1") and has("file.position/2") and has("file.pread/3"))
        ' "$out/reachability.json"
      '';
      rawFileAliasEvidence = pkgs.runCommand "exnative-raw-file-alias-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        ERL_FLAGS = "+S 2:2 -no_dot_erlang";
        LANG = "C.UTF-8";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" "$PWD/home" beam_modules beam_work native_work
        export HOME="$PWD/home"
        timeout 120 elixirc -o beam_modules ${./tests/stdlib/prerequisites/raw_file_alias.ex}
        modules="$PWD/beam_modules"
        (cd beam_work; timeout 120 elixir -pa "$modules" -e 'RawFileAliasControl.main()') \
          > "$out/beam.stdout" 2> "$out/beam.stderr"
        (cd native_work; timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS=1 ${rawFileAliasApp}) \
          > "$out/native.stdout" 2> "$out/native.stderr"
        test "$(wc -l < "$out/beam.stdout")" = 2
        test ! -s "$out/beam.stderr"
        diff -u "$out/beam.stdout" "$out/native.stdout"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        cp ${rawFileAliasApp.src}/reachability.json "$out/"
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.open/2") and has("file.close/1"))
        ' "$out/reachability.json"
      '';
      fileDescriptorInspectionEvidence = pkgs.runCommand "exnative-file-descriptor-inspection-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        ERL_FLAGS = "+S 2:2 -no_dot_erlang";
        LANG = "C.UTF-8";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" "$PWD/home" beam_modules beam_work
        export HOME="$PWD/home"
        timeout 120 elixirc -o beam_modules ${./tests/stdlib/prerequisites/file_descriptor_inspection.ex}
        modules="$PWD/beam_modules"
        (cd beam_work; timeout 120 elixir -pa "$modules" -e 'FileDescriptorInspection.main()') \
          > "$out/beam.stdout" 2> "$out/beam.stderr"
        test "$(wc -l < "$out/beam.stdout")" = 5
        test "$(tail -n 1 "$out/beam.stdout")" = completed
        test ! -s "$out/beam.stderr"
        normalize() {
          sed -E -e 's/#PID<[0-9.]+>/#PID<owner>/g' -e 's/#Reference<[0-9.]+>/#Reference<id>/g' "$1"
        }
        normalize "$out/beam.stdout" > "$out/beam.normalized"
        for entry in 'native:1:${fileDescriptorNative}' \
          'actor:1:${fileDescriptorActor}' 'actor:4:${fileDescriptorActor}'; do
          IFS=: read -r target workers executable <<< "$entry"
          label="$target-$workers"
          mkdir "$label"
          (cd "$label"; timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$executable") \
            > "$out/$label.stdout" 2> "$out/$label.stderr"
          normalize "$out/$label.stdout" > "$out/$label.normalized"
          diff -u "$out/beam.normalized" "$out/$label.normalized"
          diff -u "$out/beam.stderr" "$out/$label.stderr"
        done
        cp ${fileDescriptorNative.src}/reachability.json "$out/native.reachability.json"
        cp ${fileDescriptorActor.src}/reachability.json "$out/actor.reachability.json"
        jq -e -s 'all(.[]; .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [])' \
          "$out/native.reachability.json" "$out/actor.reachability.json"
      '';
      publicFileOpenEvidence = pkgs.runCommand "exnative-public-file-open-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam" "$PWD/home" "$PWD/runtime"
        export HOME="$PWD/home" XDG_CONFIG_HOME="$PWD/home/config" XDG_DATA_HOME="$PWD/home/data"
        export XDG_CACHE_HOME="$PWD/home/cache" XDG_STATE_HOME="$PWD/home/state" XDG_RUNTIME_DIR="$PWD/runtime"
        ERL_FLAGS="+S 2:2 -no_dot_erlang" timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/public_file_open.ex}
        for workers in 1 4; do
          mkdir "$workers-beam" "$workers-native"
          (cd "$workers-beam"; ERL_FLAGS="+S $workers:$workers -no_dot_erlang" timeout 120 elixir \
            -pa "$out/beam" -e 'PublicFileOpenContract.main()') > "$out/$workers.beam" 2> "$out/$workers.beam.stderr"
          if ! (cd "$workers-native"; timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${publicFileOpenApp}) \
            > "$out/$workers.native" 2> "$out/$workers.native.stderr"; then
            cat "$out/$workers.native" "$out/$workers.native.stderr" >&2
            exit 1
          fi
          test "$(tail -n1 "$out/$workers.beam")" = completed
          test ! -s "$out/$workers.beam.stderr"
          diff -u "$out/$workers.beam" "$out/$workers.native"
          diff -u "$out/$workers.beam.stderr" "$out/$workers.native.stderr"
        done
        diff -u "$out/1.native" "$out/4.native"
        cp ${publicFileOpenApp.src}/reachability.json "$out/reachability.json"
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("File.close/1") and has("File.Error.message/1")) and
          (.adapters | has("File.open/1") and has("File.open/2") and has("File.open/3") and
            has("File.open!/1") and has("File.open!/2") and has("File.open!/3"))
        ' "$out/reachability.json" || {
          jq '{original, original_macro_expansions, unmeasured_macro_functions, adapters, functions}' "$out/reachability.json" >&2
          exit 1
        }
      '';
      fileStreamEvidenceFor = name: fixture: entry: expectedFunctions:
      let
        app = applicationTargetWith "actor" ./tests/stdlib/prerequisites fixture
          entry { actorVendor = actorBigintVendor; };
        reference = ./tests/stdlib/prerequisites + "/${fixture}.ex";
      in pkgs.runCommand "exnative-${name}-evidence" {
        passthru = { inherit app; };
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_CRASH_DUMP_SECONDS = 0;
        expected = builtins.toJSON expectedFunctions;
        beamCall = builtins.replaceStrings [".main/0"] [".main()"] entry;
      } ''
        mkdir -p "$out/beam" "$PWD/home" "$PWD/runtime"
        export HOME="$PWD/home" XDG_CONFIG_HOME="$PWD/home/config" XDG_DATA_HOME="$PWD/home/data"
        export XDG_CACHE_HOME="$PWD/home/cache" XDG_STATE_HOME="$PWD/home/state" XDG_RUNTIME_DIR="$PWD/runtime"
        ERL_FLAGS="+S 2:2 -no_dot_erlang" timeout 120 elixirc -o "$out/beam" ${reference}
        for workers in 1 4; do
          mkdir "$workers-beam" "$workers-native"
          if ! (cd "$workers-beam"; ERL_FLAGS="+S $workers:$workers -no_dot_erlang" timeout 120 elixir \
            -pa "$out/beam" -e "$beamCall") > "$out/$workers.beam" 2> "$out/$workers.beam.stderr"; then
            cat "$out/$workers.beam" "$out/$workers.beam.stderr" >&2
            exit 1
          fi
          if ! (cd "$workers-native"; timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${app}) \
            > "$out/$workers.native" 2> "$out/$workers.native.stderr"; then
            cat "$out/$workers.native" "$out/$workers.native.stderr" >&2
            exit 1
          fi
          if [[ $(tail -n1 "$out/$workers.beam") != completed || -s "$out/$workers.beam.stderr" ]]; then
            cat "$out/$workers.beam" "$out/$workers.beam.stderr" >&2
            exit 1
          fi
          diff -u "$out/$workers.beam" "$out/$workers.native"
          diff -u "$out/$workers.beam.stderr" "$out/$workers.native.stderr"
        done
        diff -u "$out/1.native" "$out/4.native"
        cp ${app.src}/reachability.json "$out/"
        jq -e --argjson expected "$expected" '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions as $functions | all($expected[]; . as $function | $functions | has($function)))
        ' "$out/reachability.json" || {
          jq '{original, original_macro_expansions, unmeasured_macro_functions, functions}' "$out/reachability.json" >&2
          exit 1
        }
      '';
      fileStreamEvidence = fileStreamEvidenceFor "file-stream" "file_stream" "FileStreamContract.main/0" [
        "File.stream!/1" "File.stream!/2" "File.stream!/3"
        "Enumerable.File.Stream.reduce/3" "Collectable.File.Stream.into/1"
      ];
      fileStreamCountEvidence = fileStreamEvidenceFor "file-stream-count" "file_stream_count"
        "FileStreamCountContract.main/0" [ "Enumerable.File.Stream.count/1" ];
      calendarPublicShiftsEvidence = compiledEvidence {
        name = "calendar-public-shifts";
        fixture = ./tests/stdlib/prerequisites/calendar_public_shifts.ex;
        entry = "NativeCalendarPublicShiftsContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarPublicShiftsApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarPublicShiftsApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Date.shift/2") and has("Time.shift/2") and has("NaiveDateTime.shift/2") and
            has("DateTime.shift/2") and has("DateTime.shift/3") and
            has("NativeShiftCalendar.shift_date/4") and has("NativeShiftCalendar.shift_time/5") and
            has("NativeShiftCalendar.shift_naive_datetime/8")) and
          (.adapters | has("exnative_bif.calendar_shift_date/5") and has("exnative_bif.calendar_shift_time/6") and
            has("exnative_bif.calendar_shift_naive_datetime/9") and has("exnative_bif.calendar_utc_period/3") and
            has("erlang.universaltime_to_posixtime/1") and has("erlang.convert_time_unit/3"))' "$report" || {
          jq '{original, original_macro_expansions, unmeasured_macro_functions, adapters}' "$report" >&2
          exit 1
        }
        cp "$report" "$out/reachability.json"
      '';
      calendarDateRangeEvidence = compiledEvidence {
        name = "calendar-date-range";
        fixture = ./tests/stdlib/prerequisites/calendar_date_range.ex;
        entry = "NativeCalendarDateRangeContract.main";
        extra = ''
          timeout 120 elixir -pa "$out/beam" -e 'NativeCalendarDateRangeContract.descending_warning()' \
            > "$out/beam-warning.out" 2> "$out/beam-warning.stderr"
        '';
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarDateRangeApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"

        test "$(tail -n 1 "$out/beam-warning.out")" = completed
        timeout 120 env -i PATH=/unavailable ${calendarDateRangeWarningApp} \
          > "$out/native-warning.out" 2> "$out/native-warning.stderr"
        diff -u "$out/beam-warning.out" "$out/native-warning.out"
        head -n 1 "$out/beam-warning.stderr" > "$out/warning-header"
        grep -Fx 'warning: a negative range was inferred for Date.range/2, call Date.range/3 instead with -1 as third argument' \
          "$out/warning-header"
        diff -u "$out/warning-header" "$out/native-warning.stderr"

        report=${calendarDateRangeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Date.range/2") and has("Date.range/3") and has("Enumerable.Date.Range.count/1") and
            has("Enumerable.Date.Range.member?/2") and has("Enumerable.Date.Range.slice/1") and
            has("Enumerable.Date.Range.reduce/3") and has("Inspect.Date.Range.inspect/2")) and
          (.adapters | has("erlang.universaltime_to_posixtime/1") and has("erlang.posixtime_to_universaltime/1"))' "$report" || {
          jq '{original, original_macro_expansions, unmeasured_macro_functions, adapters}' "$report" >&2
          exit 1
        }
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
          ${calendarDateRangeWarningApp.src}/reachability.json
        cp "$report" "$out/reachability.json"
      '';
      calendarDurationInputsEvidence = compiledEvidence {
        name = "calendar-duration-inputs";
        fixture = ./tests/stdlib/prerequisites/calendar_duration_inputs.ex;
        entry = "NativeCalendarDurationInputsContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarDurationInputsApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarDurationInputsApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Duration.new!/1") and has("ExNative.Native.CalendarDurationInput.validate_component!/1") and
            has("Duration.__struct__/1") and has("Enumerable.reduce/3")) and
          (.adapters | has("Stream.map/2"))' "$report" || {
          jq '{original, original_macro_expansions, unmeasured_macro_functions, adapters}' "$report" >&2
          exit 1
        }
        cp "$report" "$out/reachability.json"
      '';
      calendarISOShiftsEvidence = compiledEvidence {
        name = "calendar-iso-shifts";
        fixture = ./tests/stdlib/prerequisites/calendar_iso_shifts.ex;
        entry = "NativeCalendarISOShiftsContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarISOShiftsApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarISOShiftsApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.ISO.shift_date/4") and has("Calendar.ISO.shift_naive_datetime/8") and
            has("Calendar.ISO.shift_time/5") and has("Calendar.ISO.shift_time_unit/3")) and
          (.adapters | has("erlang.universaltime_to_posixtime/1") and
            has("erlang.posixtime_to_universaltime/1") and has("erlang.convert_time_unit/3"))' "$report" || {
          jq '{original, original_macro_expansions, unmeasured_macro_functions, adapters}' "$report" >&2
          exit 1
        }
        cp "$report" "$out/reachability.json"
      '';
      calendarDurationParsingEvidence = compiledEvidence {
        name = "calendar-duration-parsing";
        fixture = ./tests/stdlib/prerequisites/calendar_duration_parsing.ex;
        entry = "NativeCalendarDurationParsingContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarDurationParsingApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarDurationParsingApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.ISO.parse_duration/1") and
            has("Duration.from_iso8601/1") and has("Duration.from_iso8601!/1") and
            has("ExNative.Native.CalendarISOText.read_fraction/1")) and
          (.adapters | has("Integer.parse/1") and has("Bitwise.band/2") and
            has("Bitwise.bor/2") and has("Bitwise.bsl/2"))' "$report"
        cp "$report" "$out/reachability.json"
      '';
      calendarDatePartsEvidence = compiledEvidence {
        name = "calendar-date-parts";
        fixture = ./tests/stdlib/prerequisites/calendar_date_parts.ex;
        entry = "NativeCalendarDatePartsContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarDatePartsApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarDatePartsApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Date.day_of_week/1") and has("Date.day_of_week/2") and
            has("Date.day_of_year/1") and has("Date.quarter_of_year/1") and has("Date.year_of_era/1") and
            has("Date.day_of_era/1") and has("Date.days_in_month/1") and has("Date.months_in_year/1") and
            has("Date.leap_year?/1") and has("Date.beginning_of_month/1") and has("Date.end_of_month/1") and
            has("Date.beginning_of_week/1") and has("Date.beginning_of_week/2") and
            has("Date.end_of_week/1") and has("Date.end_of_week/2") and
            has("Calendar.ISO.day_of_week/4") and has("Calendar.ISO.day_of_year/3") and
            has("Calendar.ISO.quarter_of_year/3") and has("Calendar.ISO.year_of_era/1") and
            has("Calendar.ISO.year_of_era/3") and has("Calendar.ISO.day_of_era/3") and
            has("Calendar.ISO.months_in_year/1") and has("Calendar.ISO.leap_year?/1") and
            has("NativeDatePartsCalendar.day_of_week/4") and
            has("NativeDatePartsCalendar.naive_datetime_to_iso_days/7")) and
          (.adapters | has("erlang.universaltime_to_posixtime/1") and has("erlang.posixtime_to_universaltime/1") and
            has("exnative_bif.calendar_day_of_week/5") and has("exnative_bif.calendar_day_of_year/4") and
            has("exnative_bif.calendar_quarter_of_year/4") and has("exnative_bif.calendar_year_of_era/4") and
            has("exnative_bif.calendar_day_of_era/4") and has("exnative_bif.calendar_days_in_month/3") and
            has("exnative_bif.calendar_months_in_year/2") and has("exnative_bif.calendar_leap_year/2"))' "$report" || {
            jq '{functions, adapters, original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      calendarDayBoundariesEvidence = compiledEvidence {
        name = "calendar-day-boundaries";
        fixture = "${./tests/stdlib/prerequisites/calendar_day_boundaries.ex} ${./tests/stdlib/prerequisites/actor_undefined_rescue.ex}";
        entry = "NativeCalendarDayBoundariesContract.main";
        extra = ''
          timeout 120 elixir -pa "$out/beam" -e 'NativeActorUndefinedRescueContract.main()' \
            > "$out/actor.beam.out" 2> "$out/actor.beam.stderr"
        '';
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarDayBoundariesApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarDayBoundariesApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.truncate/2") and has("Time.truncate/2") and
            has("NaiveDateTime.truncate/2") and has("DateTime.truncate/2") and
            has("NaiveDateTime.beginning_of_day/1") and has("NaiveDateTime.end_of_day/1") and
            has("Calendar.ISO.iso_days_to_beginning_of_day/1") and has("Calendar.ISO.iso_days_to_end_of_day/1") and
            has("NativeDayBoundaryCalendar.iso_days_to_beginning_of_day/1") and
            has("NativeDayBoundaryCalendar.iso_days_to_end_of_day/1")) and
          (.adapters | has("exnative_bif.calendar_to_iso_days/8") and has("exnative_bif.calendar_from_iso_days/2") and
            has("exnative_bif.calendar_iso_days_to_beginning_of_day/2") and has("exnative_bif.calendar_iso_days_to_end_of_day/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"

        test "$(tail -n 1 "$out/actor.beam.out")" = completed
        test ! -s "$out/actor.beam.stderr"
        for workers in 1 4; do
          prefix="$out/actor-$workers"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${actorUndefinedRescueApp} \
            > "$prefix.out" 2> "$prefix.stderr"
          diff -u "$out/actor.beam.out" "$prefix.out"
          diff -u "$out/actor.beam.stderr" "$prefix.stderr"
        done
        actor_report=${actorUndefinedRescueApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Time.convert!/2")) and
          (.adapters | has("exnative_bif.calendar_time_from_day_fraction/2") and has("erlang.error/1"))' "$actor_report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$actor_report" >&2
            exit 1
          }
        cp "$actor_report" "$out/actor-reachability.json"
      '';
      naiveTimeComparisonEvidence = compiledEvidence {
        name = "naive-time-comparison";
        fixture = ./tests/stdlib/prerequisites/naive_time_comparison.ex;
        entry = "NativeNaiveTimeComparisonContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${naiveTimeComparisonApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${naiveTimeComparisonApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("NaiveDateTime.compare/2") and has("NaiveDateTime.before?/2") and has("NaiveDateTime.after?/2") and
            has("NaiveDateTime.diff/2") and has("NaiveDateTime.diff/3") and has("NaiveDateTime.convert!/2") and
            has("NaiveDateTime.to_string/1") and has("Calendar.ISO.naive_datetime_to_string/7") and
            has("Calendar.ISO.naive_datetime_to_string/8") and
            has("NativeComparisonEraCalendar.naive_datetime_to_string/7") and
            has("NativeComparisonNoonCalendar.day_rollover_relative_to_midnight_utc/0")) and
          (.adapters | has("erlang.convert_time_unit/3") and has("exnative_bif.calendar_to_iso_days/8") and
            has("exnative_bif.calendar_naive_datetime_to_string/8") and has("exnative_bif.calendar_day_rollover/1"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      timeFractionOperationsEvidence = compiledEvidence {
        name = "time-fraction-operations";
        fixture = ./tests/stdlib/prerequisites/time_fraction_operations.ex;
        entry = "NativeTimeFractionOperationsContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${timeFractionOperationsApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${timeFractionOperationsApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Time.compare/2") and has("Time.before?/2") and has("Time.after?/2") and
            has("Time.diff/2") and has("Time.diff/3") and has("Time.convert/2") and has("Time.convert!/2") and
            has("Time.from_seconds_after_midnight/1") and has("Time.from_seconds_after_midnight/2") and
            has("Time.from_seconds_after_midnight/3") and has("Time.to_seconds_after_midnight/1") and
            has("NativeQuarterSecondClock.time_to_day_fraction/4") and has("NativeQuarterSecondClock.time_from_day_fraction/1")) and
          (.adapters | has("erlang.convert_time_unit/3") and has("exnative_bif.calendar_time_to_day_fraction/5") and
            has("exnative_bif.calendar_time_from_day_fraction/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      dateTimeAddFormatEvidence = compiledEvidence {
        name = "datetime-add-format";
        fixture = ./tests/stdlib/prerequisites/datetime_add_format.ex;
        entry = "NativeDateTimeAddFormatContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dateTimeAddFormatApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeAddFormatApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.add/2") and has("DateTime.add/3") and has("DateTime.add/4") and
            has("DateTime.shift_zone!/2") and has("DateTime.shift_zone!/3") and has("DateTime.to_string/1") and
            has("Calendar.ISO.datetime_to_string/11") and has("Calendar.ISO.datetime_to_string/12") and
            has("NativeDateTimeAddCalendar.datetime_to_string/11")) and
          (.adapters | has("erlang.convert_time_unit/3") and has("exnative_bif.calendar_utc_period/3") and
            has("exnative_bif.calendar_datetime_to_string/12"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      naiveTimeAddEvidence = compiledEvidence {
        name = "naive-time-add";
        fixture = ./tests/stdlib/prerequisites/naive_time_add.ex;
        entry = "NativeNaiveTimeAddContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${naiveTimeAddApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${naiveTimeAddApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Time.add/2") and has("Time.add/3") and
            has("NaiveDateTime.add/2") and has("NaiveDateTime.add/3") and
            has("Calendar.ISO.time_unit_to_precision/1") and has("Calendar.ISO.shift_time_unit/3") and
            has("NativeArithmeticCalendar.naive_datetime_to_iso_days/7") and
            has("NativeArithmeticCalendar.naive_datetime_from_iso_days/1")) and
          (.adapters | has("erlang.convert_time_unit/3") and has("exnative_bif.calendar_to_iso_days/8") and
            has("exnative_bif.calendar_from_iso_days/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      calendarFixedUnitsEvidence = compiledEvidence {
        name = "calendar-fixed-units";
        fixture = ./tests/stdlib/prerequisites/calendar_fixed_units.ex;
        entry = "NativeCalendarFixedUnitsContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${calendarFixedUnitsApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${calendarFixedUnitsApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Calendar.ISO.shift_time_unit/3") and has("Calendar.ISO.time_unit_to_precision/1") and
            has("Calendar.ISO.add_day_fraction_to_iso_days/3") and has("Calendar.ISO.naive_datetime_from_iso_days/1")) and
          (.adapters | has("erlang.convert_time_unit/3") and has("System.convert_time_unit/3") and
            has("erlang.universaltime_to_posixtime/1") and has("erlang.posixtime_to_universaltime/1"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      dateTimeComparisonEvidence = compiledEvidence {
        name = "datetime-comparison";
        fixture = ./tests/stdlib/prerequisites/datetime_comparison.ex;
        entry = "NativeDateTimeComparisonContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dateTimeComparisonApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeComparisonApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.compare/2") and has("DateTime.before?/2") and has("DateTime.after?/2") and
            has("DateTime.diff/2") and has("DateTime.diff/3") and has("Calendar.ISO.iso_days_to_unit/2") and
            has("NativeFractionComparisonCalendar.naive_datetime_to_iso_days/7")) and
          (.adapters | has("erlang.convert_time_unit/3") and has("exnative_bif.calendar_to_iso_days/8"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      dateTimeNowEvidence = pkgs.runCommand "exnative-datetime-now-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam"
        timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/datetime_now.ex}
        timeout 120 elixir -pa "$out/beam" -e 'NativeDateTimeNowContract.main()' \
          > "$out/beam.out" 2> "$out/beam.stderr"
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        if grep -Fq false "$out/beam.out"; then
          cat "$out/beam.out" >&2
          exit 1
        fi
        timeout 120 env -i PATH=/unavailable ${dateTimeNowApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeNowApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.now/1") and has("DateTime.now/2") and
            has("DateTime.now!/1") and has("DateTime.now!/2") and has("DateTime.utc_now/0") and
            has("DateTime.shift_zone/3") and has("NativeDateTimeNowDatabase.time_zone_period_from_utc_iso_days/2")) and
          (.adapters | has("os.system_time/0") and has("exnative_bif.calendar_utc_period/3") and
            has("Application.fetch_env!/2"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      dateTimeUtcNowEvidence = pkgs.runCommand "exnative-datetime-utc-now-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out/beam"
        timeout 120 elixirc -o "$out/beam" ${./tests/stdlib/prerequisites/datetime_utc_now.ex}
        timeout 120 elixir -pa "$out/beam" -e 'NativeDateTimeUtcNowContract.main()' \
          > "$out/beam.out" 2> "$out/beam.stderr"
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        if grep -Fq false "$out/beam.out"; then
          cat "$out/beam.out" >&2
          exit 1
        fi
        timeout 120 env -i PATH=/unavailable ${dateTimeUtcNowApp} > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -u "$out/beam.stderr" "$out/native.stderr"
        report=${dateTimeUtcNowApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("DateTime.utc_now/0") and has("DateTime.utc_now/1") and
            has("DateTime.utc_now/2") and has("DateTime.from_unix!/3") and has("DateTime.to_unix/2")) and
          (.adapters | has("os.system_time/0") and has("os.system_time/1") and
            has("System.os_time/1") and has("erlang.posixtime_to_universaltime/1"))' "$report" || {
            jq '{original, original_macro_expansions, unmeasured_macro_functions}' "$report" >&2
            exit 1
          }
        cp "$report" "$out/reachability.json"
      '';
      dynamicStructEvidence = compiledEvidence {
        name = "dynamic-struct";
        fixture = ./tests/stdlib/prerequisites/dynamic_struct.ex;
        entry = "NativeDynamicStructContract.main";
      } ''
        test "$(tail -n 1 "$out/beam.out")" = completed
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${dynamicStructApp} > "$out/native.out" 2> "$out/native.stderr"
        cmp "$out/beam.out" "$out/native.out"
        cmp "$out/beam.stderr" "$out/native.stderr"
        report=${dynamicStructApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Kernel.struct!/2")) and
          (.adapters | has("exnative_bif.update_struct_field/3") and has("exnative_bif.validate_struct_result/2"))' "$report"
        cp "$report" "$out/reachability.json"
      '';
      mapIteratorEvidence = compareCorpus "map-iterator" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/map_iterator.ex} \
          -e 'NativeMapIteratorContract.main()' > "$out/beam.out" 2> "$out/beam.stderr"
        ELIXIR_REPORTS=${./tests/m9/elixir-reports.exs} timeout 120 bash ${./tests/m9/elixir-reports.sh} \
          elixir 3 ${./tests/stdlib/prerequisites/map_iterator.ex} NativeMapIteratorContract actor_required \
          > "$out/actor.beam.reports"
        test -s "$out/actor.beam.reports"
        for workers in 1 2 4; do
          prefix="$out/actor-$workers"
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir -r ${./tests/stdlib/prerequisites/map_iterator.ex} \
            -e 'Logger.configure(level: :none); NativeMapIteratorContract.actor_required()' \
            > "$prefix.beam" 2> "$prefix.beam.stderr"
        done
      '' ''
        test ! -s "$out/beam.stderr"
        grep -Fxq ':callback_badarg' "$out/beam.out"
        test "$(tail -n 1 "$out/beam.out")" = completed
        timeout 120 env -i PATH=/unavailable ${mapIteratorApp} > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        report=${mapIteratorApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("maps.iterator/1") and has("maps.iterator/2") and has("maps.next/1") and
            has("maps.fold/3") and has("maps.foreach/2") and has("maps.list_from_input/1")
            and has("maps.map/2") and has("maps.filter/2") and has("maps.filtermap/2")) and
          (.adapters | has("erts_internal.cmp_term/2") and has("maps.to_list/1") and
            has("maps.keys/1") and has("maps.values/1") and has("maps.get/2") and has("maps.get/3") and
            has("erlang.map_get/2") and has("Map.fetch!/2") and has("maps.is_key/2") and has("maps.update/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
        for workers in 1 2 4; do
          prefix="$out/actor-$workers"
          test ! -s "$prefix.beam.stderr"
          grep -Fq '{:strict_monitor, {:missing, 2}, ' "$prefix.beam"
          grep -Fxq 'maps.is_key monitor matched' "$prefix.beam"
          grep -Fxq 'maps.update monitor matched' "$prefix.beam"
          test "$(tail -n 1 "$prefix.beam")" = 'actor completed'
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${mapLookupActor} \
            > "$prefix.native" 2> "$prefix.native.stderr"
          bash ${./tests/m9/elixir-reports.sh} native 3 "$prefix.native.stderr" |
            diff -u "$out/actor.beam.reports" -
          cmp "$prefix.beam" "$prefix.native"
        done
        report=${mapLookupActor.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("maps.get/2") and has("maps.is_key/2") and has("maps.update/3"))' "$report"
        cp "$report" "$out/actor-reachability.json"
      '';
      regexPatternInspectionEvidence = scriptEvidence {
        name = "regex-pattern-inspection";
        fixture = ./tests/stdlib/prerequisites/regex_pattern_inspection.ex;
        entry = "NativeRegexPatternInspectionContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${regexPatternInspectionApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        report=${regexPatternInspectionApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Regex.import/1")) and
          (.adapters | has("re.inspect/2") and has("re.compile/1") and has("re.compile/2") and has("re.import/1") and
            has("re.run/2") and has("re.run/3") and
            has("Regex.re_pattern/1") and has("Regex.names/1") and
            has("Regex.source/1") and has("Regex.opts/1") and has("Regex.escape/1") and
            has("Regex.run/2") and has("Regex.run/3") and has("Regex.scan/2") and has("Regex.scan/3") and
            has("Regex.named_captures/2") and has("Regex.named_captures/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      stringCaseModesEvidence = scriptEvidence {
        name = "string-case-modes";
        fixture = ./tests/stdlib/prerequisites/string_case_modes.ex;
        entry = "NativeStringCaseModesContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${stringCaseModesApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        report=${stringCaseModesApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.upcase/1") and has("String.upcase/2") and
            has("String.downcase/1") and has("String.downcase/2") and has("String.capitalize/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      stringWhitespaceEvidence = scriptEvidence {
        name = "string-whitespace";
        fixture = ./tests/stdlib/prerequisites/string_whitespace.ex;
        entry = "NativeStringWhitespaceContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${stringWhitespaceApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        report=${stringWhitespaceApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.trim/1") and has("String.trim/2") and
            has("String.trim_leading/1") and has("String.trim_leading/2") and
            has("String.trim_trailing/1") and has("String.trim_trailing/2") and
            has("String.split/1") and has("String.codepoints/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      stringCapitalizeEvidence = quietScriptEvidence {
        name = "string-capitalize";
        fixture = ./tests/stdlib/prerequisites/string_capitalize.ex;
        entry = "NativeStringCapitalizeContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${stringCapitalizeApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        status=0
        timeout 120 env -i PATH=/unavailable ${bareStringCapitalizeApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr" || status=$?
        test "$status" = 1
        test ! -s "$out/bare.stdout"
        grep -Fx '** (ArgumentError) argument error' "$out/bare.stderr"
        report=${stringCapitalizeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.capitalize/1") and has("String.capitalize/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      stringPaddingEvidence = scriptEvidence {
        name = "string-padding";
        fixture = ./tests/stdlib/prerequisites/string_padding.ex;
        entry = "NativeStringPaddingContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${stringPaddingApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        report=${stringPaddingApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("String.pad_leading/2") and has("String.pad_leading/3") and
           has("String.pad_trailing/2") and has("String.pad_trailing/3")) and
          (.adapters | has("String.length/1") and has("String.graphemes/1") and has("binary.copy/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      stringEdgesEvidence = scriptEvidence {
        name = "string-edges";
        fixture = ./tests/stdlib/prerequisites/string_edges.ex;
        entry = "NativeStringEdgesContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${stringEdgesApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        timeout 120 env -i PATH=/unavailable ${stringEdgesBare} \
          > "$out/bare.out" 2> "$out/bare.stderr"
        test ! -s "$out/bare.stderr"
        printf '%s' '→→→→' | cmp - "$out/bare.out"
        report=${stringEdgesApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("String.replace_leading/3") and has("String.replace_trailing/3") and
           has("String.replace_suffix/3")) and
          (.adapters | has("String.replace_prefix/3") and has("String.trim_leading/2") and
           has("String.trim_trailing/2") and has("binary.copy/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("String.replace_trailing/3"))' ${stringEdgesBare.src}/reachability.json
      '';
      nestedCodepointEvidence = scriptEvidence {
        name = "nested-codepoint";
        fixture = ./tests/stdlib/prerequisites/unicode_nested_codepoint.ex;
        entry = "NativeNestedCodepointContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${nestedCodepointApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        report=${nestedCodepointApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.capabilities | has("nested-unicode-codepoint")) and (.adapters | has("unicode_util.cp/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      nestedGraphemeEvidence = graphemeEvidence {
        name = "nested-grapheme";
        fixture = ./tests/stdlib/prerequisites/unicode_nested_grapheme.ex;
        entry = "NativeNestedGraphemeContract.main";
        flags = "+S 2:2";
      } ''
        test ! -s "$out/beam.stderr"
        test "$(wc -l < "$out/beam.out")" = 809
        test "$(tail -n 1 "$out/beam.out")" = complete
        timeout 120 env -i PATH=/unavailable ${nestedGraphemeApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        timeout 120 env -i PATH=/unavailable ${nestedGraphemeBare} \
          > "$out/bare.out" 2> "$out/bare.stderr"
        test ! -s "$out/bare.out"
        test ! -s "$out/bare.stderr"
        for report in ${nestedGraphemeApp.src}/reachability.json ${nestedGraphemeBare.src}/reachability.json; do
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.capabilities | has("nested-unicode-grapheme")) and (.adapters | has("unicode_util.gc/1")) and
            (.functions | has("string.next_grapheme/1"))
          ' "$report"
        done
        jq -e '(.functions | has("string.next_codepoint/1")) and (.adapters | has("unicode_util.cp/1"))' \
          ${nestedGraphemeApp.src}/reachability.json
        cp ${nestedGraphemeApp.src}/reachability.json "$out/reachability.json"
      '';
      erlangStringLengthEvidence =
        let modes = "binary nested";
        in compareCorpus "erlang-string-length" ''
          mkdir beam
          ${compileReference "beam" ./tests/stdlib/prerequisites/erlang_string_length.ex null}
          for mode in ${modes}; do
            timeout 120 elixir -pa beam -e 'NativeErlangStringLengthContract.main()' -- "$mode" \
              > "$out/beam-$mode.out" 2>"$out/beam-$mode.stderr"
          done
        '' ''
          for mode in ${modes}; do
            test ! -s "$out/beam-$mode.stderr"
            test "$(tail -n 1 "$out/beam-$mode.out")" = complete
            timeout 120 env -i PATH=/unavailable ${erlangStringLengthApp} "$mode" \
              > "$out/native-$mode.out" 2>"$out/native-$mode.stderr"
            test ! -s "$out/native-$mode.stderr"
            diff -u "$out/beam-$mode.out" "$out/native-$mode.out"
          done
          timeout 120 env -i PATH=/unavailable ${erlangStringLengthBare} \
            > "$out/bare.out" 2>"$out/bare.stderr"
          test ! -s "$out/bare.out"
          test ! -s "$out/bare.stderr"
          for report in ${erlangStringLengthApp.src}/reachability.json ${erlangStringLengthBare.src}/reachability.json; do
            jq -e '
              .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
              (.adapters | has("string.length/1"))
            ' "$report"
          done
          cp ${erlangStringLengthApp.src}/reachability.json "$out/reachability.json"
        '';
      improperGraphemeEvidence = graphemeEvidence {
        name = "improper-grapheme";
        fixture = ./tests/stdlib/prerequisites/unicode_improper_grapheme.ex;
        entry = "NativeImproperGraphemeContract.main";
        flags = "+S 2:2 +fnu";
      } ''
        test ! -s "$out/beam.stderr"
        test "$(wc -l < "$out/beam.out")" = 776
        test "$(tail -n 1 "$out/beam.out")" = complete
        timeout 120 env -i PATH=/unavailable ${improperGraphemeApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        for application in ${bareImproperLength} ${bareImproperGrapheme} ${bareImproperCodepoint}; do
          test_name=$(basename "$application")
          timeout 120 env -i PATH=/unavailable "$application" \
            > "$out/$test_name.stdout" 2> "$out/$test_name.stderr"
          test ! -s "$out/$test_name.stdout"
          test ! -s "$out/$test_name.stderr"
        done
        for report in ${improperGraphemeApp.src}/reachability.json ${bareImproperLength.src}/reachability.json ${bareImproperGrapheme.src}/reachability.json; do
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.capabilities | has("improper-unicode-grapheme"))
          ' "$report"
        done
        jq -e '(.original == {}) and (.original_macro_expansions == {}) and
          (.unmeasured_macro_functions == []) and
          (.capabilities | has("improper-unicode-codepoint")) and
          (.functions | has("string.next_codepoint/1"))' ${bareImproperCodepoint.src}/reachability.json
        jq -e '(.adapters | has("unicode_util.gc/1") and has("unicode_util.cp/1") and
          has("string.length/1")) and (.functions | has("string.next_grapheme/1") and
          has("string.next_codepoint/1"))' ${improperGraphemeApp.src}/reachability.json
        cp ${improperGraphemeApp.src}/reachability.json "$out/reachability.json"
      '';
      stringBagDistanceEvidence = scriptEvidence {
        name = "string-bag-distance";
        fixture = ./tests/stdlib/prerequisites/string_bag_distance.ex;
        entry = "NativeStringBagDistanceContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${stringBagDistanceApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        report=${stringBagDistanceApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.bag_distance/2") and has("String.graphemes/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      stringCharacterTraitsEvidence = scriptEvidence {
        name = "string-character-traits";
        fixture = ./tests/stdlib/prerequisites/string_character_traits.ex;
        entry = "NativeStringCharacterTraitsContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        timeout 120 env -i PATH=/unavailable ${stringCharacterTraitsApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        report=${stringCharacterTraitsApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.printable?/1") and has("String.printable?/2") and has("String.chunk/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      processDictionarySnapshotEvidence = compareCorpus "process-dictionary-snapshot" ''
        mkdir -p "$out/main" "$out/actor"
        reference_dictionary() {
          local entry="$1" workers="$2" prefix="$out/$1/$2"
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
            -r ${./tests/stdlib/prerequisites/process_dictionary_snapshot.ex} \
            -e "{pid, reference} = spawn_monitor(fn -> NativeProcessDictionarySnapshotContract.$entry() end);
                receive do
                  {:DOWN, ^reference, :process, ^pid, :normal} -> :ok
                  {:DOWN, ^reference, :process, ^pid, reason} -> exit(reason)
                end" > "$prefix.beam" 2> "$prefix.beam.stderr"
        }
        reference_dictionary main 1
        for workers in 1 2 4; do
          reference_dictionary actor "$workers"
        done
      '' ''
        compare_dictionary() {
          local ending="$2" exe="$3" workers="$4" prefix="$out/$1/$4"
          test "$(tail -n 1 "$prefix.beam")" = "$ending"
          test ! -s "$prefix.beam.stderr"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$exe" \
            > "$prefix.native" 2> "$prefix.native.stderr"
          cmp "$prefix.beam" "$prefix.native"
          cmp "$prefix.beam.stderr" "$prefix.native.stderr"
        }
        compare_dictionary main completed ${processDictionarySnapshotApp} 1
        for workers in 1 2 4; do
          compare_dictionary actor 'actor completed' ${processDictionarySnapshotActor} "$workers"
        done
        cp ${processDictionarySnapshotApp.src}/reachability.json "$out/main/reachability.json"
        cp ${processDictionarySnapshotActor.src}/reachability.json "$out/actor/reachability.json"
        for report in "$out/main/reachability.json" "$out/actor/reachability.json"; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("erlang.get/0") and has("erlang.get_keys/0") and
              has("erlang.get_keys/1") and has("erlang.erase/0"))' "$report"
        done
      '';
      erlangMatchErrorEvidence = compareCorpus "erlang-match-error" ''
        mkdir -p "$out/main" "$out/actor"
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/erlang_match_error.ex} \
          -e 'NativeErlangMatchErrorContract.main()' > "$out/beam.out" 2> "$out/beam.stderr"
        for workers in 1 2 4; do
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
            -r ${./tests/stdlib/prerequisites/erlang_match_error.ex} \
            -e 'Logger.configure(level: :none); NativeErlangMatchErrorContract.actor()' \
            > "$out/actor/$workers.beam" 2> "$out/actor/$workers.beam.stderr"
        done
      '' ''
        timeout 120 env -i PATH=/unavailable ${erlangMatchErrorApp} > "$out/native.out" 2> "$out/native.stderr"
        test "$(tail -n 1 "$out/beam.out")" = completed
        cmp "$out/beam.out" "$out/native.out"
        cmp "$out/beam.stderr" "$out/native.stderr"
        # The report of the process names the place, as Elixir's log does.
        printf '%s\n' '** (BadMapError) expected a map, got:' "" '    5' "" \
          '    erlang_match_error.ex:26: NativeErlangMatchErrorContract.bad_map/1' > "$out/actor/stderr.expected"
        for workers in 1 2 4; do
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${erlangMatchErrorActor} \
            > "$out/actor/$workers.native" 2> "$out/actor/$workers.native.stderr"
          test "$(tail -n 1 "$out/actor/$workers.beam")" = 'actor completed'
          test ! -s "$out/actor/$workers.beam.stderr"
          cmp "$out/actor/$workers.beam" "$out/actor/$workers.native"
          sed -E 's|^    [^ ]*erlang_match_error\.ex:|    erlang_match_error.ex:|' "$out/actor/$workers.native.stderr" |
            diff -u "$out/actor/stderr.expected" -
        done
        cp ${erlangMatchErrorApp.src}/reachability.json "$out/main/reachability.json"
        cp ${erlangMatchErrorActor.src}/reachability.json "$out/actor/reachability.json"
        for report in "$out/main/reachability.json" "$out/actor/reachability.json"; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("erlang.error/1"))' "$report"
        done
      '';
      binaryDeviceEvidence =
        let workerCounts = "1 2 4";
        in compareReferenceWith { copy = copyCorpus; } "binary-device" ''
          timeout 120 elixir -r ${./tests/stdlib/prerequisites/binary_device.ex} \
            -e 'NativeBinaryDeviceContract.main()' > "$out/beam.out" 2>"$out/beam.stderr"
          timeout 120 elixir -r ${./tests/stdlib/prerequisites/binary_device.ex} \
            -e 'NativeBinaryDeviceContract.bare()' > "$out/beam-bare.out"
          timeout 120 elixir -r ${./tests/stdlib/prerequisites/erlang_atom_error.ex} \
            -e 'NativeErlangAtomErrorContract.main()' > "$out/atom-error.beam" 2> "$out/atom-error.beam.stderr"
          for workers in ${workerCounts}; do
            ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
              -r ${./tests/stdlib/prerequisites/process_binary_output.ex} \
              -e 'NativeProcessBinaryOutputContract.main()' \
              > "$out/process-$workers.beam" 2> "$out/process-$workers.beam.stderr"
            test ! -s "$out/process-$workers.beam.stderr"
            test "$(tail -n 1 "$out/process-$workers.beam")" = completed
            ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
              -r ${./tests/stdlib/prerequisites/erlang_atom_error.ex} \
              -e 'Logger.configure(level: :none); NativeErlangAtomErrorContract.actor()' \
              > "$out/atom-error-$workers.beam" 2> "$out/atom-error-$workers.beam.stderr"
          done
          ELIXIR_REPORTS=${./tests/m9/elixir-reports.exs} timeout 120 bash ${./tests/m9/elixir-reports.sh} \
            elixir 2 ${./tests/stdlib/prerequisites/erlang_atom_error.ex} NativeErlangAtomErrorContract actor \
            > "$out/atom-error.beam.reports"
          test -s "$out/atom-error.beam.reports"
        '' ''
          timeout 120 env -i PATH=/unavailable ${binaryDeviceApp} \
            > "$out/native.out" 2>"$out/native.stderr"
          cmp "$out/beam.out" "$out/native.out"
          cmp "$out/beam.stderr" "$out/native.stderr"
          timeout 120 env -i PATH=/unavailable ${binaryDeviceBare} > "$out/native-bare.out"
          cmp "$out/beam-bare.out" "$out/native-bare.out"
          for report in ${binaryDeviceApp.src}/reachability.json ${binaryDeviceBare.src}/reachability.json; do
            jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
              (.functions | has("IO.binwrite/1") and has("IO.binwrite/2")) and
              (.adapters | has("unicode.characters_to_binary/3"))' "$report"
          done
          cp ${binaryDeviceApp.src}/reachability.json "$out/reachability.json"
          jq -e '.adapters | has("file.write/2")' "$out/reachability.json"
          for workers in ${workerCounts}; do
            if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processBinaryOutputApp} \
              > "$out/process-$workers.native" 2> "$out/process-$workers.native.stderr" ||
              [ -s "$out/process-$workers.native.stderr" ]; then
              cat "$out/process-$workers.native.stderr" >&2
              exit 1
            fi
            diff -u "$out/process-$workers.beam" "$out/process-$workers.native"
          done
          report=${processBinaryOutputApp.src}/reachability.json
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.functions | has("ExNative.Native.IoRequest.request/2") and has("IO.binwrite/1") and has("IO.binwrite/2")) and
            (.adapters | has("file.write/2") and has("exnative_bif.io_input_device/1") and has("erlang.monitor/2"))
          ' "$report"
          mkdir "$out/process"
          cp "$report" "$out/process/reachability.json"
          timeout 120 env -i PATH=/unavailable ${erlangAtomErrorApp} \
            > "$out/atom-error.native" 2> "$out/atom-error.native.stderr"
          test "$(tail -n 1 "$out/atom-error.beam")" = completed
          cmp "$out/atom-error.beam" "$out/atom-error.native"
          cmp "$out/atom-error.beam.stderr" "$out/atom-error.native.stderr"
          for workers in ${workerCounts}; do
            timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${erlangAtomErrorActor} \
              > "$out/atom-error-$workers.native" 2> "$out/atom-error-$workers.native.stderr"
            test "$(tail -n 1 "$out/atom-error-$workers.beam")" = 'actor completed'
            test ! -s "$out/atom-error-$workers.beam.stderr"
            cmp "$out/atom-error-$workers.beam" "$out/atom-error-$workers.native"
            bash ${./tests/m9/elixir-reports.sh} native 2 "$out/atom-error-$workers.native.stderr" |
              diff -u "$out/atom-error.beam.reports" -
          done
          mkdir "$out/atom-error" "$out/atom-error-actor"
          cp ${erlangAtomErrorApp.src}/reachability.json "$out/atom-error/reachability.json"
          cp ${erlangAtomErrorActor.src}/reachability.json "$out/atom-error-actor/reachability.json"
          for report in "$out/atom-error/reachability.json" "$out/atom-error-actor/reachability.json"; do
            jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
              (.adapters | has("erlang.error/1"))' "$report"
          done
        '';
      ioWriteEvidence = compareCorpus "io-write" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/io_write.ex} \
          -e 'NativeIoWriteContract.main()' > "$out/beam.out" 2> "$out/beam.stderr"
        mkdir "$out/actor"
        for workers in 1 2 4; do
          prefix="$out/actor/$workers"
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
            -r ${./tests/stdlib/prerequisites/process_io_output.ex} \
            -e 'NativeProcessIOOutputContract.main()' > "$prefix.beam" 2> "$prefix.beam.stderr"
        done
      '' ''
        timeout 120 env -i PATH=/unavailable ${ioWriteApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        cmp "$out/beam.out" "$out/native.out"
        cmp "$out/beam.stderr" "$out/native.stderr"
        printf '%s\n' 'error😀stderraliasline' | cmp - "$out/native.stderr"
        timeout 120 env -i PATH=/unavailable ${bareIoWriteApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr"
        printf '%s' '→' | cmp - "$out/bare.stdout"
        test ! -s "$out/bare.stderr"
        for workers in 1 2 4; do
          prefix="$out/actor/$workers"
          test "$(tail -n 1 "$prefix.beam")" = completed
          if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${actorIoWriteApp} \
            > "$prefix.native" 2> "$prefix.native.stderr"; then
            cat "$prefix.native.stderr" >&2
            exit 1
          fi
          diff -u "$prefix.beam" "$prefix.native"
          cmp "$prefix.beam.stderr" "$prefix.native.stderr"
          printf '%s\n' 'actor stderrpublic stderr line' | cmp - "$prefix.native.stderr"
        done
        report=${ioWriteApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("io.put_chars/1") and has("io.put_chars/2") and
           has("IO.write/1") and has("IO.write/2") and has("IO.puts/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
        report=${actorIoWriteApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("io.put_chars/1") and has("io.put_chars/2") and
           has("exnative_bif.io_input_device/1") and has("exnative_bif.host_put_chars/2") and
           has("IO.write/1") and has("IO.write/2") and has("IO.puts/1") and has("IO.puts/2"))
        ' "$report"
        cp "$report" "$out/actor/reachability.json"
      '';
      fileInfoEvidence = pkgs.runCommand "exnative-file-info-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" fixture/subdir
        cd fixture
        printf '%s' 'payload' > leaf
        touch -t 200007011230.40 leaf
        touch -d @-3000000000 ancient
        touch -d @300000000000 future
        ln leaf leaf-hard
        ln -s leaf leaf-link
        ln -s missing broken
        ln -s subdir dir-link
        # Permission checks follow links after lstat, potentially updating
        # atime. Give each probe its own link and snapshot it before each run.
        ln -s leaf leaf-stat
        ln -s missing broken-stat
        ln -s leaf leaf-bang
        ln -s subdir dir-bang
        links=(leaf-link broken dir-link leaf-stat broken-stat leaf-bang dir-bang)
        touch -h -a -d @946684801 "''${links[@]}"
        snapshot() {
          link_times=()
          for link in "''${links[@]}"; do
            seconds=$(stat -c %X "$link")
            case "$link" in
              leaf-link) link_times+=("$(TZ="$zone" date -d "@$seconds" '+{{%Y, %-m, %-d}, {%-H, %-M, %-S}}')") ;;
              leaf-stat|leaf-bang) link_times+=("$(TZ=UTC0 date -d "@$seconds" '+{{%Y, %-m, %-d}, {%-H, %-M, %-S}}')") ;;
              *) link_times+=("$seconds") ;;
            esac
          done
        }
        for zone in UTC0 'EST5EDT,M3.2.0,M11.1.0'; do
          snapshot
          timeout 120 env TZ="$zone" elixir -r ${./tests/stdlib/prerequisites/file_info.ex} \
            -e 'NativeFileInfoContract.main()' -- "''${link_times[@]}" > "$out/$zone.beam.out"
          snapshot
          timeout 120 env -i TZ="$zone" PATH=/unavailable ${fileInfoApp} "''${link_times[@]}" \
            > "$out/$zone.native.out" 2> "$out/$zone.native.stderr"
          diff -u "$out/$zone.beam.out" "$out/$zone.native.out"
          test ! -s "$out/$zone.native.stderr"
        done
        timeout 120 env -i TZ=UTC0 PATH=/unavailable ${bareFileInfoApp} \
          > "$out/bare.stdout" 2> "$out/bare.stderr"
        test ! -s "$out/bare.stdout" && test ! -s "$out/bare.stderr"
        report=${fileInfoApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("exnative_bif.file_info/3") and has("file.read_file_info/1") and
           has("file.read_file_info/2") and has("file.read_link_info/1") and has("file.read_link_info/2") and
           has("File.stat/1") and has("File.stat/2") and has("File.stat!/1") and has("File.stat!/2") and
           has("File.lstat/1") and has("File.lstat/2") and has("File.lstat!/1") and has("File.lstat!/2") and
           has("File.Stat.from_record/1") and has("File.Stat.to_record/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      systemHomeEvidence = environmentEvidence {
        name = "system-home";
        modes = "empty set absent";
        setup = ''
          case "$mode" in
            empty) home_argument=('HOME=') ;;
            set) home_argument=('HOME=/fixture/café') ;;
            absent) home_argument=() ;;
          esac
        '';
        oracle = ''
          timeout 120 env -i "PATH=$PATH" "''${home_argument[@]}" LC_ALL=C.UTF-8 \
            'ERL_FLAGS=+S 2:2 -no_dot_erlang' ERL_CRASH_DUMP_SECONDS=0 ${elixir}/bin/elixir \
            -r ${./tests/stdlib/prerequisites/system_home.ex} \
            -e 'NativeSystemHomeContract.main()' > "$out/$mode.beam.out"
        '';
        native = ''
          timeout 120 env -i "''${home_argument[@]}" ${systemHomeApp} \
            > "$out/$mode.native.out" 2> "$out/$mode.stderr"
        '';
      } ''
        timeout 120 env -i HOME=/fixture/required ${requiredHomeApp} > "$out/required.stdout" 2> "$out/required.stderr"
        test ! -s "$out/required.stdout"
        test ! -s "$out/required.stderr"
        report=${systemHomeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("init.get_argument/1") and has("System.user_home/0") and has("System.user_home!/0"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      readFileEvidence = pkgs.runCommand "exnative-read-file-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir -p "$out" empty-dir 'café' loop
        printf 'native\000binary\377\n' > bytes
        printf 'accent café\n' > 'café/fixture'
        ln -s bytes link
        ln -s missing broken
        ln -s self loop/self
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/read_file.ex} \
          -e 'NativeReadFileContract.main()' > "$out/beam.out"
        timeout 120 env -i PATH=/unavailable ${readFileApp} \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        if [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr"
          exit 1
        fi
        report=${readFileApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.read_file/1") and has("file.read_file/2") and has("File.read/1") and has("File.read/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      writeFileEvidence = pkgs.runCommand "exnative-write-file-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" beam/{directory,café} native/{directory,café} bare
        (cd beam && timeout 120 elixir -r ${./tests/stdlib/prerequisites/write_file.ex} \
          -e 'NativeWriteFileContract.main()') > "$out/beam.out"
        (cd native && timeout 120 env -i PATH=/unavailable ${writeFileApp}) \
          > "$out/native.out" 2> "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        diff -r beam native
        if [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr"
          exit 1
        fi
        (cd bare && timeout 120 env -i ${bareWriteFileApp}) \
          > "$out/bare.stdout" 2> "$out/bare.stderr"
        test ! -s "$out/bare.stdout" && test ! -s "$out/bare.stderr"
        printf written | cmp - bare/bare
        report=${writeFileApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.write_file/2") and has("file.write_file/3") and
           has("File.write/2") and has("File.write/3") and has("File.write!/2") and has("File.write!/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      osEnvironmentEvidence = environmentEvidence {
        name = "os-environment";
        modes = "empty populated";
        setup = ''
          values=()
          if [[ "$mode" == populated ]]; then
            values=('EXN_EMPTY=' 'EXN_é=val=ξ' $'EXN_INVALID=abc\377' $'EXN_\377=opaque')
          fi
        '';
        oracle = ''
          timeout 120 env -i "PATH=$PATH" "HOME=$TMPDIR" LC_ALL=C.UTF-8 'ERL_FLAGS=+S 2:2' \
            ERL_CRASH_DUMP_SECONDS=0 "''${values[@]}" ${elixir}/bin/elixir \
            -r ${./tests/stdlib/prerequisites/os_environment.ex} -e '
              for {name, _} <- :os.env(), not List.starts_with?(name, ~c"EXN_") do
                :os.unsetenv(name)
              end
              NativeOsEnvironmentContract.main()
            ' > "$out/$mode.beam.out"
        '';
        native = ''
          timeout 120 env -i "''${values[@]}" ${osEnvironmentApp} \
            > "$out/$mode.native.out" 2> "$out/$mode.stderr"
        '';
      } ''
        report=${osEnvironmentApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("os.env/0") and has("os.getenv/0") and has("os.getenv/2") and has("System.get_env/0"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      workingDirectoryEvidence = pkgs.runCommand "exnative-working-directory-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir -p "$out" 'working-café' unlinked-beam unlinked-native
        timeout 120 env -i PATH=/unavailable ${workingDirectoryOnlyApp} \
          > "$out/cwd-only.out" 2> "$out/cwd-only.stderr"
        test ! -s "$out/cwd-only.out"
        test ! -s "$out/cwd-only.stderr"
        (
          cd 'working-café'
          timeout 120 elixir -r ${./tests/stdlib/prerequisites/working_directory.ex} \
            -e 'NativeWorkingDirectoryContract.main()' > "$out/normal.beam.out"
          timeout 120 env -i PATH=/unavailable ${workingDirectoryApp} \
            > "$out/normal.native.out" 2> "$out/normal.stderr"
        )
        (
          cd unlinked-beam
          timeout 120 elixir -r ${./tests/stdlib/prerequisites/working_directory.ex} \
            -e 'File.rmdir!(File.cwd!()); NativeWorkingDirectoryContract.main()' > "$out/unlinked.beam.out"
        )
        (
          parent=$PWD
          cd unlinked-native
          rmdir "$parent/unlinked-native"
          timeout 120 env -i PATH=/unavailable ${workingDirectoryApp} \
            > "$out/unlinked.native.out" 2> "$out/unlinked.stderr"
        )
        for mode in normal unlinked; do
          diff -u "$out/$mode.beam.out" "$out/$mode.native.out"
          if [[ -s "$out/$mode.stderr" ]]; then
            cat "$out/$mode.stderr"
            exit 1
          fi
        done
        report=${workingDirectoryApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("file.get_cwd/0") and has("File.cwd/0"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      findExecutableEvidence = pkgs.runCommand "exnative-find-executable-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir -p "$out" first/folder first/sub second 'quoted path'
        install -m 644 /dev/null first/tool
        install -m 100 /dev/null second/tool
        install -m 755 /dev/null tool
        install -m 755 /dev/null 'quoted path/tool'
        install -m 755 /dev/null 'quoted path/café'
        install -m 755 /dev/null first/sub/program
        ln -s ../second/tool first/link

        for kind in complete empty absent; do
          case "$kind" in
            complete) export EXN_TEST_PATH='first:second:"quoted path"' ;;
            empty) export EXN_TEST_PATH="" ;;
            absent) unset EXN_TEST_PATH ;;
          esac
          timeout 120 elixir -r ${./tests/stdlib/prerequisites/find_executable.ex} -e '
            case System.get_env("EXN_TEST_PATH") do
              nil -> System.delete_env("PATH")
              path -> System.put_env("PATH", path)
            end
            NativeFindExecutableContract.main()
          ' > "$out/$kind.beam.out"
          if [[ "$kind" == absent ]]; then
            timeout 120 env -i ${findExecutableApp} > "$out/$kind.native.out" 2> "$out/$kind.stderr"
          else
            timeout 120 env -i "PATH=$EXN_TEST_PATH" ${findExecutableApp} > "$out/$kind.native.out" 2> "$out/$kind.stderr"
          fi
          diff -u "$out/$kind.beam.out" "$out/$kind.native.out"
          if [[ -s "$out/$kind.stderr" ]]; then
            cat "$out/$kind.stderr"
            exit 1
          fi
        done

        report=${findExecutableApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("os.find_executable/1") and has("os.find_executable/2") and has("System.find_executable/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      filenameEvidence = stdoutScriptEvidence {
        name = "filename";
        fixture = ./tests/stdlib/prerequisites/filename.ex;
        entry = "NativeFilenameContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${filenameJoinOnlyApp} \
          > "$out/join-only.out" 2> "$out/join-only.stderr"
        test ! -s "$out/join-only.out"
        test ! -s "$out/join-only.stderr"
        timeout 120 env -i PATH=/unavailable ${filenameApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        report=${filenameApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          ((.adapters | keys) as $adapters |
          [
            "filename.basename/1", "filename.basename/2", "filename.dirname/1", "filename.extension/1",
            "filename.rootname/1", "filename.rootname/2", "filename.split/1", "filename.pathtype/1",
            "Path.basename/1", "Path.basename/2", "Path.dirname/1", "Path.extname/1",
            "Path.rootname/1", "Path.rootname/2", "Path.split/1", "Path.type/1", "Path.relative/1",
            "filename.join/1", "filename.join/2", "Path.join/1", "Path.join/2",
            "os.type/0"
          ] | all(. as $entry | $adapters | index($entry) != null))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      pathAbsnameEvidence = pkgs.runCommand "exnative-path-absname-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2 +fnu";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" compiled stable/cwd
        elixirc -o compiled ${./tests/stdlib/prerequisites/path_absname.ex} 2> "$out/compile.stderr"
        test ! -s "$out/compile.stderr"
        compiled="$PWD/compiled"
        (cd stable/cwd && timeout 120 elixir -pa "$compiled" -e 'NativePathAbsnameContract.main()') \
          > "$out/beam.out" 2> "$out/beam.stderr"
        (cd stable/cwd && timeout 120 env -i PATH=/unavailable ${pathAbsnameApp}) \
          > "$out/native.out" 2> "$out/native.stderr"
        test ! -s "$out/beam.stderr"
        test ! -s "$out/native.stderr"
        test "$(tail -n 1 "$out/beam.out")" = complete
        test "$(grep -Fxc 'base function called' "$out/beam.out")" = 1
        grep -Fx '{:long_filename, true}' "$out/beam.out"
        cmp "$out/beam.out" "$out/native.out"
        (cd stable/cwd && timeout 120 env -i PATH=/unavailable ${barePathAbsnameApp}) \
          > "$out/bare.out" 2> "$out/bare.stderr"
        test ! -s "$out/bare.out"
        test ! -s "$out/bare.stderr"
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Path.absname/2"))' ${barePathAbsnameApp.src}/reachability.json
        report=${pathAbsnameApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Path.absname/1") and has("Path.absname/2") and
            has("filename.absname/1") and has("filename.absname/2")) and
          (.adapters | has("exnative_bif.path_absolute_name/2") and has("exnative_bif.filename_absolute_name/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      pathLexicalEvidence = pkgs.runCommand "exnative-path-lexical-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2 +fnu -no_dot_erlang";
        ERL_CRASH_DUMP_SECONDS = 0;
      } ''
        mkdir -p "$out" compiled stable/cwd private/home cwd-beam cwd-native
        elixirc -o compiled ${./tests/stdlib/prerequisites/path_lexical.ex} \
          ${./tests/stdlib/prerequisites/path_missing_cwd.ex} 2> "$out/compile.stderr" \
          || { cat "$out/compile.stderr" >&2; exit 1; }
        test ! -s "$out/compile.stderr"
        compiled="$PWD/compiled"
        home="$PWD/private/home"
        (cd stable/cwd && timeout 120 env HOME="$home" elixir -pa "$compiled" \
          -e 'NativePathLexicalContract.main()') \
          > "$out/beam.out" 2> "$out/beam.stderr" || { cat "$out/beam.stderr" >&2; exit 1; }
        (cd stable/cwd && timeout 120 env -i HOME="$home" PATH=/unavailable ${pathLexicalApp}) \
          > "$out/native.out" 2> "$out/native.stderr" || { cat "$out/native.stderr" >&2; exit 1; }
        test "$(tail -n 1 "$out/beam.out")" = complete
        test ! -s "$out/beam.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"

        for mode in empty absent; do
          home_argument=()
          if [[ $mode == empty ]]; then home_argument=('HOME='); fi
          (cd stable/cwd && timeout 120 env -i "PATH=$PATH" "''${home_argument[@]}" LC_ALL=C.UTF-8 \
            "ERL_FLAGS=$ERL_FLAGS" ERL_CRASH_DUMP_SECONDS=0 elixir -pa "$compiled" \
            -e 'NativePathLexicalContract.home()') \
            > "$out/$mode.beam" 2> "$out/$mode.beam.stderr" || { cat "$out/$mode.beam.stderr" >&2; exit 1; }
          (cd stable/cwd && timeout 120 env -i "''${home_argument[@]}" PATH=/unavailable ${pathLexicalHomeApp}) \
            > "$out/$mode.native" 2> "$out/$mode.native.stderr" || { cat "$out/$mode.native.stderr" >&2; exit 1; }
          test "$(tail -n 1 "$out/$mode.beam")" = complete
          test ! -s "$out/$mode.beam.stderr"
          test ! -s "$out/$mode.native.stderr"
          diff -u "$out/$mode.beam" "$out/$mode.native"
        done

        ls -ld "$PWD/cwd-beam" "$PWD/cwd-native" > "$out/cwd-fixtures"
        timeout 120 elixir -pa "$compiled" -e 'NativePathMissingCwd.main()' -- "$PWD/cwd-beam" \
          > "$out/cwd.beam" 2> "$out/cwd.beam.stderr" || { cat "$out/cwd.beam.stderr" >&2; exit 1; }
        timeout 120 env -i PATH=/unavailable ${pathMissingCwdApp} "$PWD/cwd-native" \
          > "$out/cwd.native" 2> "$out/cwd.native.stderr" || { cat "$out/cwd.native.stderr" >&2; exit 1; }
        test "$(tail -n 1 "$out/cwd.beam")" = complete
        grep -Fx '{:get_cwd, {:error, :enoent}}' "$out/cwd.beam"
        test ! -s "$out/cwd.beam.stderr"
        test ! -s "$out/cwd.native.stderr"
        diff -u "$out/cwd.beam" "$out/cwd.native"

        timeout 120 env -i PATH=/unavailable ${barePathExpandApp} > "$out/bare.out" 2> "$out/bare.stderr"
        test ! -s "$out/bare.out"
        test ! -s "$out/bare.stderr"
        report=${pathLexicalApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Path.expand/1") and has("Path.expand/2") and has("Path.relative_to/2") and
            has("Path.relative_to/3") and has("Path.relative_to_cwd/1") and has("Path.relative_to_cwd/2")) and
          (.adapters | has("binary.split/3") and has("System.user_home!/0") and
            has("file.get_cwd/0") and has("os.type/0"))
        ' "$report"
        cp "$report" "$out/reachability.json"
        for report in ${pathLexicalHomeApp.src}/reachability.json ${barePathExpandApp.src}/reachability.json ${pathMissingCwdApp.src}/reachability.json; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' "$report"
        done
      '';
      pathChardataEvidence =
        let
          modes = "list binary";
          selectArgument = ''
            arguments=()
            if [[ $mode == binary ]]; then arguments=(binary); fi
          '';
        in compareCorpusWith "+S 2:2 +fnu -no_dot_erlang" "path-chardata" ''
          mkdir compiled
          elixirc -o compiled ${./tests/stdlib/prerequisites/path_chardata.ex} \
            2> "$out/compile.stderr" || { cat "$out/compile.stderr" >&2; exit 1; }
          test ! -s "$out/compile.stderr"
          for mode in ${modes}; do
            ${selectArgument}
            timeout 120 elixir -pa compiled -e 'NativePathChardataContract.main()' -- "''${arguments[@]}" \
              > "$out/$mode.beam" 2> "$out/$mode.beam.stderr" || { cat "$out/$mode.beam.stderr" >&2; exit 1; }
          done
        '' ''
          for mode in ${modes}; do
            ${selectArgument}
            timeout 120 env -i PATH=/unavailable ${pathChardataApp} "''${arguments[@]}" \
              > "$out/$mode.native" 2> "$out/$mode.native.stderr" || { cat "$out/$mode.native.stderr" >&2; exit 1; }
            test "$(tail -n 1 "$out/$mode.beam")" = complete
            test "$(wc -l < "$out/$mode.beam")" = 127
            test ! -s "$out/$mode.beam.stderr"
            test ! -s "$out/$mode.native.stderr"
            diff -u "$out/$mode.beam" "$out/$mode.native"
          done
          timeout 120 env -i PATH=/unavailable ${barePathChardataApp} \
            > "$out/bare.out" 2> "$out/bare.stderr"
          test ! -s "$out/bare.out"
          test ! -s "$out/bare.stderr"
          for report in ${pathChardataApp.src}/reachability.json ${barePathChardataApp.src}/reachability.json; do
            jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
              (.capabilities | has("filename-chardata"))' "$report"
          done
          cp ${pathChardataApp.src}/reachability.json "$out/reachability.json"
        '';
      pathArgumentEvidence = rescueEvidence {
        name = "path-argument";
        fixture = ./tests/stdlib/prerequisites/path_argument_reasons.ex;
        entry = "NativePathArgumentReasons.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${pathArgumentApp} \
          > "$out/native.out" 2> "$out/native.stderr" || { cat "$out/native.stderr" >&2; exit 1; }
        test "$(tail -n 1 "$out/beam.out")" = complete
        test ! -s "$out/beam.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        timeout 120 env -i PATH=/unavailable ${barePathArgumentApp} \
          > "$out/bare.out" 2> "$out/bare.stderr"
        test ! -s "$out/bare.out"
        test ! -s "$out/bare.stderr"
        for report in ${pathArgumentApp.src}/reachability.json ${barePathArgumentApp.src}/reachability.json; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.capabilities | has("filename-chardata") and has("catch-error"))' "$report"
        done
        cp ${pathArgumentApp.src}/reachability.json "$out/reachability.json"
      '';
      unicodeRescueEvidence = rescueEvidence {
        name = "unicode-rescue";
        fixture = ./tests/stdlib/prerequisites/unicode_rescue.ex;
        entry = "NativeUnicodeRescueContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${unicodeRescueApp} \
          > "$out/native.out" 2> "$out/native.stderr" || { cat "$out/native.stderr" >&2; exit 1; }
        test "$(tail -n 1 "$out/beam.out")" = complete
        test ! -s "$out/beam.stderr"
        test ! -s "$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        timeout 120 env -i PATH=/unavailable ${bareUnicodeRescueApp} \
          > "$out/bare.out" 2> "$out/bare.stderr"
        test ! -s "$out/bare.out"
        test ! -s "$out/bare.stderr"
        for report in ${unicodeRescueApp.src}/reachability.json ${bareUnicodeRescueApp.src}/reachability.json; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.capabilities | has("filename-chardata") and has("rescue-exception-struct"))' "$report"
        done
        cp ${unicodeRescueApp.src}/reachability.json "$out/reachability.json"
      '';
      pathSurfaceEvidence = pkgs.runCommand "exnative-path-surface-evidence" {
        nativeBuildInputs = [ pkgs.jq ];
        LANG = "C";
      } ''
        set -o pipefail
        mkdir "$out"
        awk -F '\t' '$1 == "elixir" && $2 == "Path" && $3 == "function" {print $2 "." $4 "/" $5}' \
          ${elixirStdlibInventory}/public-arities.tsv | sort -u > "$out/documented"
        test -s "$out/documented"
        for report in \
          ${filenameEvidence}/reachability.json \
          ${safeRelativePathEvidence}/native.reachability.json \
          ${pathWildcardEvidence}/reachability.json \
          ${pathAbsnameEvidence}/reachability.json \
          ${pathLexicalEvidence}/reachability.json \
          ${pathChardataEvidence}/reachability.json; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' "$report" >&2 || exit 1
          jq -r '(.adapters | keys[]), (.functions | keys[])' "$report" || exit 1
        done | sort -u > "$out/reached"
        comm -23 "$out/documented" "$out/reached" > "$out/missing"
        test ! -s "$out/missing" || { cat "$out/missing" >&2; exit 1; }
        printf 'Verified %s documented Path arities through clean native reports\n' "$(wc -l < "$out/documented")"
      '';
      unicodeConversionApp = applicationFor ./tests/stdlib/native "unicode_conversion"
        "NativeUnicodeConversionContract.main/0" bigintVendor;
      unicodeConversionErrors = applicationFor ./tests/stdlib/native "unicode_conversion"
        "NativeUnicodeConversionContract.errors/0" bigintVendor;
      unicodeConversionEvidence =
        let failures = "incomplete invalid";
        in compareReference "unicode-conversion" ''
          timeout 120 elixir -r ${./tests/stdlib/native/unicode_conversion.ex} \
            -e 'NativeUnicodeConversionContract.main()' > "$out/beam.out"
          for kind in ${failures}; do
            beam_status=0
            timeout 120 elixir -r ${./tests/stdlib/native/unicode_conversion.ex} \
              -e 'NativeUnicodeConversionContract.errors()' -- "$kind" \
              > "$out/beam-$kind.stdout" 2> "$out/beam-$kind.stderr" || beam_status=$?
            test "$beam_status" = 1
          done
        '' ''
          timeout 120 env -i PATH=/unavailable ${unicodeConversionApp} > "$out/native.out"
          diff -u "$out/beam.out" "$out/native.out"
          for kind in ${failures}; do
            native_status=0
            timeout 120 env -i PATH=/unavailable ${unicodeConversionErrors} "$kind" \
              > "$out/native-$kind.stdout" 2> "$out/native-$kind.stderr" || native_status=$?
            test "$native_status" = 1
            test ! -s "$out/beam-$kind.stdout"
            test ! -s "$out/native-$kind.stdout"
            head -n 1 "$out/beam-$kind.stderr" > "$out/beam-$kind.message"
            head -n 1 "$out/native-$kind.stderr" > "$out/native-$kind.message"
            grep -F "** (UnicodeConversionError) $kind encoding" "$out/beam-$kind.message"
            diff -u "$out/beam-$kind.message" "$out/native-$kind.message"
          done
          report=${unicodeConversionApp.src}/reachability.json
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("unicode.characters_to_binary/1") and has("unicode.characters_to_binary/3") and
              has("unicode.characters_to_list/1") and has("String.to_charlist/1"))
          ' "$report"
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("String.to_charlist/1"))
          ' ${unicodeConversionErrors.src}/reachability.json
          cp "$report" "$out/reachability.json"
        '';
      stringUnicodeEvidence = compareReference "string-unicode" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/string_unicode.ex} \
          -e 'NativeStringUnicodeContract.main()' > "$out/beam.out"
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/string_unicode.ex} \
          -e 'NativeStringUnicodeContract.normalize_only()' > "$out/beam-normalize-only.out"
      '' ''
        timeout 120 env -i PATH=/unavailable ${stringUnicodeApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        timeout 120 env -i PATH=/unavailable ${stringNormalizeOnly} > "$out/native-normalize-only.out"
        diff -u "$out/beam-normalize-only.out" "$out/native-normalize-only.out"
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.normalize/2"))' ${stringNormalizeOnly.src}/reachability.json
        report=${stringUnicodeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.count/2") and has("String.equivalent?/2") and
            has("String.normalize/2") and has("String.split/2") and has("String.split/3") and
            has("binary.matches/2") and has("binary.compile_pattern/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      stringUtf8Bare = builtins.map (entry:
        applicationWith ./tests/stdlib/prerequisites "string_utf8" "NativeStringUtf8Contract.${entry}/0" { }
      ) [ "bare_valid" "bare_repair" "bare_character" ];
      stringUtf8Evidence = compareReference "string-utf8" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/string_utf8.ex} \
          -e 'NativeStringUtf8Contract.main()' > "$out/beam.out"
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/string_utf8_corpus.ex} \
          -e 'NativeStringUtf8Corpus.main()' > "$out/beam.hex"
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/string_byte_slice.ex} \
          -e 'NativeStringByteSliceContract.main()' > "$out/beam-slices.out"
      '' ''
        timeout 120 env -i PATH=/unavailable ${stringUtf8App} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        timeout 120 env -i PATH=/unavailable ${stringUtf8CorpusApp} > "$out/native.hex"
        cmp "$out/beam.hex" "$out/native.hex"
        timeout 120 env -i PATH=/unavailable ${stringByteSliceApp} > "$out/native-slices.out"
        diff -u "$out/beam-slices.out" "$out/native-slices.out"
        timeout 120 env -i PATH=/unavailable ${stringByteSliceBare}
        for report in ${stringByteSliceApp.src}/reachability.json ${stringByteSliceBare.src}/reachability.json; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("String.byte_slice/3"))' "$report"
        done
        for application in ${builtins.concatStringsSep " " (builtins.map toString stringUtf8Bare)}; do
          timeout 120 env -i PATH=/unavailable "$application"
        done
        for report in ${stringUtf8App.src}/reachability.json ${stringUtf8CorpusApp.src}/reachability.json \
          ${builtins.concatStringsSep " " (builtins.map (application: "${application.src}/reachability.json") stringUtf8Bare)}; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' "$report"
        done
        cp ${stringUtf8App.src}/reachability.json "$out/reachability.json"
        jq -e '.adapters | has("String.valid?/1") and has("String.valid?/2") and
          has("String.valid_character?/1") and has("String.replace_invalid/1") and
          has("String.replace_invalid/2")' "$out/reachability.json"
        mkdir "$out/byte-slice"
        cp ${stringByteSliceApp.src}/reachability.json "$out/byte-slice/reachability.json"
      '';
      stringRangeSliceEvidence = compareReference "string-range-slice" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/string_range_slice.ex} \
          -e 'NativeStringRangeSliceContract.main()' > "$out/beam.out" 2>"$out/beam.stderr"
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/string_range_slice.ex} \
          -e 'NativeStringRangeSliceContract.legacy()' > "$out/beam-legacy.out" 2>"$out/beam-legacy.stderr"
      '' ''
        timeout 120 env -i PATH=/unavailable ${stringRangeSliceApp} \
          > "$out/native.out" 2>"$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        sed -n '/^warning: negative steps are not supported in String.slice\/2/p' \
          "$out/beam.stderr" > "$out/beam-warnings"
        test "$(wc -l < "$out/beam-warnings")" = 10
        diff -u "$out/beam-warnings" "$out/native.stderr"
        timeout 120 env -i PATH=/unavailable ${stringLegacySliceApp} \
          > "$out/native-legacy.out" 2>"$out/native-legacy.stderr"
        diff -u "$out/beam-legacy.out" "$out/native-legacy.out"
        sed -n '/^warning: negative steps are not supported in String.slice\/2/p' \
          "$out/beam-legacy.stderr" > "$out/beam-legacy-warnings"
        test "$(wc -l < "$out/beam-legacy-warnings")" = 1
        diff -u "$out/beam-legacy-warnings" "$out/native-legacy.stderr"
        for report in ${stringRangeSliceApp.src}/reachability.json ${stringLegacySliceApp.src}/reachability.json; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("String.slice/2") and has("String.slice/3"))' "$report"
        done
        cp ${stringRangeSliceApp.src}/reachability.json "$out/reachability.json"
      '';
      unicodeNormalizationConformance = pkgs.runCommand "exnative-unicode-normalization-conformance" {
        nativeBuildInputs = [ rust elixir beam.erlang ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir "$out"
        cat ${./crates/exnative-cli/src/unicode_normalization.rs} \
          ${unicodeCaseData}/normalization.rs \
          ${./crates/exnative-cli/src/runtime/unicode_normalization.rs} > normalize.rs
        cp ${./tests/stdlib/prerequisites/unicode_probe.rs} probe.rs
        rustc --edition=2024 -O -D warnings probe.rs -o probe
        elixir ${./tests/stdlib/prerequisites/unicode_oracle.exs} \
          ${beam.erlang.src}/lib/stdlib/test/unicode_util_SUITE_data/NormalizationTest.txt \
          "$out/expected.tsv" > "$out/elixir.txt"
        cat "$out/elixir.txt"
        env -i PATH=/unavailable ./probe < "$out/expected.tsv" | tee "$out/native.txt"
      '';
      unicodeNormalizationPublicConformance = pkgs.runCommand "exnative-unicode-normalization-public-conformance" {
        nativeBuildInputs = [ rust elixir beam.erlang ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir "$out" beam
        cat ${./crates/exnative-cli/src/unicode_normalization.rs} \
          ${unicodeCaseData}/normalization.rs \
          ${./crates/exnative-cli/src/runtime/unicode_normalization.rs} > normalize.rs
        cp ${./tests/stdlib/unicode_normalization/scalar_identity.rs} scalar_identity.rs
        rustc --edition=2024 -O -D warnings scalar_identity.rs -o scalar_identity
        published=${unicodeNormalizationConformance}/expected.tsv
        elixir ${./tests/stdlib/unicode_normalization/ordering_corpus.exs} \
          ${beam.erlang.src}/lib/stdlib/uc_spec/UnicodeData.txt "$published" "$out/ordering.tsv" \
          | tee "$out/ordering.txt"
        test "$(wc -l < "$out/ordering.tsv")" = 100757
        cat "$published" "$out/ordering.tsv" > corpus.tsv
        elixir ${./tests/stdlib/unicode_normalization/public_cases.exs} corpus.tsv "$out"
        env -i PATH=/unavailable ./scalar_identity < "$out/covered-scalars" | tee "$out/scalars.txt"
        elixirc -o beam ${./tests/stdlib/unicode_normalization/string_conformance.ex}
        elixir -pa beam -e '
          [input] = System.argv()
          Enum.each(File.stream!(input), fn line ->
            NativeStringNormalizationConformance.observe(String.trim_trailing(line, "\n"))
          end)
        ' -- "$out/string.inputs" > "$out/string.beam" 2> "$out/string.beam.stderr"
        test ! -s "$out/string.beam.stderr"
        diff -u "$out/string.expected" "$out/string.beam"
        printf '%s public String cases\n' "$(wc -l < "$out/string.inputs")" | tee "$out/public.txt"
      '';
      unicodeNormalizationEvidence =
        let samples = ''"ﬁ lé 가" "é Ǻ Å" "" malformed truncated pictograph'';
        in compareReference "unicode-normalization" ''
          for sample in ${samples}; do
            elixir -r ${./tests/stdlib/prerequisites/unicode_binary.ex} \
              -e 'ErlangUnicodeNormalizationContract.main()' -- "$sample" >> "$out/beam.out"
          done
        '' ''
          for sample in ${samples}; do
            env -i PATH=/unavailable ${unicodeNormalizationApp} "$sample" >> "$out/native.out"
          done
          diff -u "$out/beam.out" "$out/native.out"
          cat ${unicodeNormalizationConformance}/elixir.txt \
            ${unicodeNormalizationConformance}/native.txt > "$out/conformance.txt"
          corpus=${unicodeNormalizationPublicConformance}
          cat "$corpus/scalars.txt" "$corpus/ordering.txt" "$corpus/public.txt" >> "$out/conformance.txt"
          ${progressLimit} 60 4m xargs -r -d '\n' -s 98304 env -i PATH=/unavailable \
            ${stringNormalizationConformanceApp} < "$corpus/string.inputs" \
            > "$out/string.native" 2> "$out/string.native.stderr"
          test ! -s "$out/string.native.stderr"
          diff -u "$corpus/string.expected" "$out/string.native"
          mkdir "$out/string"
          string_report=${stringNormalizationConformanceApp.src}/reachability.json
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("String.normalize/2") and has("String.equivalent?/2"))' "$string_report"
          cp "$string_report" "$out/string/reachability.json"
          report=${unicodeNormalizationApp.src}/reachability.json
          jq -e '
            .entry as $entry | .adapters as $adapters |
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            all(("nfc", "nfd", "nfkc", "nfkd"); "unicode.characters_to_\(.)_binary/1" as $mfa |
              $adapters[$mfa] == [$entry, "ErlangUnicodeNormalizationContract.normalize/2", $mfa])
          ' "$report"
          cp "$report" "$out/reachability.json"
        '';
      processAliasApp = applicationTargetWith "actor" ./tests/stdlib/native "process_alias"
        "NativeProcessAliasContract.main/0" { actorVendor = actorBigintVendor; };
      processAliasEvidence = stdoutScriptEvidence {
        name = "process-alias";
        fixture = ./tests/stdlib/native/process_alias.ex;
        entry = "NativeProcessAliasContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${processAliasApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        report=${processAliasApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.alias/0") and has("erlang.alias/1") and
            has("erlang.unalias/1") and has("erlang.send/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      processMonitorApp = applicationTargetWith "actor" ./tests/stdlib/native "process_monitor"
        "NativeProcessMonitorContract.main/0" { actorVendor = actorBigintVendor; };
      staticApplyApp = applicationWith ./tests/stdlib/native "static_apply"
        "NativeStaticApplyContract.main/0" { cargoVendor = bigintVendor; };
      staticApplyEvidence = stdoutScriptEvidence {
        name = "static-apply";
        fixture = ./tests/stdlib/native/static_apply.ex;
        entry = "NativeStaticApplyContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${staticApplyApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        status=0
        ${independentCompiler}/bin/exn check ${./tests/stdlib/native/static_apply.ex} --entry NativeStaticApplyContract.unresolved/0 \
          --native --diagnostics json > "$out/unresolved.stdout" 2> "$out/unresolved.json" || status=$?
        test "$status" = 1
        jq -e '.code == "EXN-TYPE-UNRESOLVED" and .message == "apply/3 needs a statically resolved module"' "$out/unresolved.json"
        report=${staticApplyApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.apply/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      runtimeCodeEvidence = pkgs.runCommand "exnative-runtime-code-evidence" {
        nativeBuildInputs = [ independentCompiler pkgs.jq ];
        LANG = "C.UTF-8";
      } ''
        mkdir "$out"
        env -i PATH=/unavailable ${runtimeCodeApp} > "$out/build-time.out"
        printf '42\n' | diff -u - "$out/build-time.out"
        for mode in native actor; do
          for spec in evaluate:Code.eval_string/1 apply_eval:Code.eval_quoted/1 load:code.load_binary/3 require_at_runtime:Code.require_file/1; do
            entry=''${spec%%:*}
            call=''${spec#*:}
            status=0
            exn check ${./tests/stdlib/prerequisites/runtime_code.ex} --"$mode" \
              --entry "RuntimeCodeFixture.$entry/0" --diagnostics json \
              > "$out/$mode-$entry.stdout" 2> "$out/$mode-$entry.json" || status=$?
            test "$status" = 1
            jq -e --arg call "$call" '
              .code == "EXN-RUNTIME-CODE" and
              .message == ($call + " requires runtime code evaluation or loading") and
              (.span.file | endswith("runtime_code.ex"))
            ' "$out/$mode-$entry.json"
          done
        done
      '';
      binaryReplaceEvidence = compareReference "binary-replace" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/binary_replace.ex} \
          -e 'BinaryReplaceContract.main()' > "$out/beam.out"
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/binary_replace.ex} \
          -e 'BinaryReplaceContract.deprecated_option()' > "$out/beam-deprecated.out" 2>"$out/beam-deprecated.stderr"
      '' ''
        timeout 120 env -i PATH=/unavailable ${binaryReplaceApp} > "$out/native.out" 2>"$out/native.stderr"
        diff -u "$out/beam.out" "$out/native.out"
        test ! -s "$out/native.stderr"
        timeout 120 env -i PATH=/unavailable ${binaryReplaceDeprecatedApp} \
          > "$out/native-deprecated.out" 2>"$out/native-deprecated.stderr"
        diff -u "$out/beam-deprecated.out" "$out/native-deprecated.out"
        sed -n '/^warning: String.replace\/4 /p' "$out/beam-deprecated.stderr" > "$out/beam-deprecation-warnings"
        test "$(wc -l < "$out/beam-deprecation-warnings")" = 3
        diff -u "$out/beam-deprecation-warnings" "$out/native-deprecated.stderr"
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("binary.replace/4") and has("String.replace/4"))' ${binaryReplaceDeprecatedApp.src}/reachability.json
        cp ${binaryReplaceApp.src}/reachability.json "$out/reachability.json"
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("binary.replace/3") and has("binary.replace/4") and
            has("String.replace/3") and has("String.replace/4") and
            has("Regex.replace/3") and has("Regex.replace/4"))
        ' "$out/reachability.json"
      '';
      stringSplitterEvidence =
        let modes = "graphemes list compiled binary";
        in compareReference "string-splitter" ''
          timeout 120 elixir -r ${./tests/stdlib/prerequisites/string_splitter.ex} \
            -e 'NativeStringSplitterContract.main()' > "$out/beam.out"
          for mode in ${modes}; do
            timeout 120 elixir -r ${./tests/stdlib/prerequisites/string_splitter.ex} \
              -e 'NativeStringSplitterContract.selected_pattern()' -- "$mode" > "$out/beam-$mode.out"
          done
        '' ''
          timeout 120 env -i PATH=/unavailable ${stringSplitterApp} > "$out/native.out"
          diff -u "$out/beam.out" "$out/native.out"
          for mode in ${modes}; do
            timeout 120 env -i PATH=/unavailable ${stringSplitterSelected} "$mode" > "$out/native-$mode.out"
            diff -u "$out/beam-$mode.out" "$out/native-$mode.out"
          done
          for report in ${stringSplitterApp.src}/reachability.json ${stringSplitterSelected.src}/reachability.json; do
            jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
              (.adapters | has("String.splitter/3") and has("Stream.unfold/2"))' "$report"
          done
          cp ${stringSplitterApp.src}/reachability.json "$out/reachability.json"
          jq -e '(.adapters | has("String.splitter/2") and has("binary.compile_pattern/1") and
            has("binary.split/2") and has("exnative_bif.enumerable_function_reduce/6")) and
            (.functions | has("Enumerable.reduce/3"))' "$out/reachability.json"
        '';
      # Only fixtures whose output depends exclusively on pinned inputs
      # belong here. Live clocks and host state need a common sandbox.
      compareReference = compareReferenceWith {
        copy = reference: ''cp ${reference}/beam* "$out/"'';
      };
      # Both programs start with an explicit environment. Replay the same
      # setup so that an empty value stays distinct from a missing variable.
      environmentEvidence = { name, modes, setup, oracle, native }: checks:
        let each = run: ''
          for mode in ${modes}; do
            ${setup}
            ${run}
          done
        '';
        in compareReferenceWith { flags = null; copy = copyCorpus; } name
          (each oracle) ((each (native + ''
            diff -u "$out/$mode.beam.out" "$out/$mode.native.out"
            if [[ -s "$out/$mode.stderr" ]]; then
              cat "$out/$mode.stderr"
              exit 1
            fi
          '')) + checks);
      compareCorpus = compareCorpusWith "+S 2:2";
      copyCorpus = reference: ''cp -R --no-preserve=mode ${reference}/. "$out/"'';
      compareCorpusWith = flags: compareReferenceWith {
        inherit flags;
        environment = { ERL_CRASH_DUMP_SECONDS = 0; };
        copy = copyCorpus;
      };
      # Fixed inputs allow both profiles to reuse compiled fixture
      # modules and their output. Keep live clock checks in their own sandbox.
      # Compare deterministic compiler diagnostics too. Keep the intentional
      # type warning in the fixture that exercises the invalid argument.
      compileReference = directory: fixture: warning: ''
        timeout 120 elixirc -o ${directory} ${fixture} 2>compile.stderr || {
          cat compile.stderr >&2
          exit 1
        }
        ${if warning == null then ''
          test ! -s compile.stderr || { cat compile.stderr >&2; exit 1; }
        '' else ''
          cat compile.stderr >&2
          grep -Fq '${warning}' compile.stderr
          test "$(grep -c 'warning:' compile.stderr)" = 1
        ''}
      '';
      compiledEvidence = { name, fixture, entry, warning ? null, extra ? "" }: compareCorpus name (''
        mkdir -p "$out/beam"
        ${compileReference ''"$out/beam"'' fixture warning}
        timeout 120 elixir -pa "$out/beam" -e '${entry}()' \
          > "$out/beam.out" 2> "$out/beam.stderr"
      '' + extra);
      graphemeEvidence = { name, fixture, entry, flags }: assert builtins.isString flags && flags != ""; compareCorpusWith flags name ''
        mkdir beam
        ${compileReference "beam" fixture null}
        timeout 120 elixir -pa beam -e '${entry}()' \
          > "$out/beam.out" 2> "$out/beam.stderr"
      '';
      rescueEvidence = { name, fixture, entry }:
        compareCorpusWith "+S 2:2 +fnu -no_dot_erlang" name ''
          mkdir compiled
          elixirc -o compiled ${fixture} \
            2> "$out/compile.stderr" || { cat "$out/compile.stderr" >&2; exit 1; }
          test ! -s "$out/compile.stderr"
          timeout 120 elixir -pa compiled -e '${entry}()' \
            > "$out/beam.out" 2> "$out/beam.stderr" || { cat "$out/beam.stderr" >&2; exit 1; }
        '';
      scriptEvidence = scriptWith compareCorpus;
      # These fixtures historically published only stdout from Elixir.
      # Reject unexpected diagnostics while keeping the evidence layout.
      quietScriptEvidence = quietScriptWith { ERL_CRASH_DUMP_SECONDS = 0; };
      stdoutScriptEvidence = quietScriptWith {};
      quietScriptWith = environment: scriptWith (compareReferenceWith {
        inherit environment;
        copy = reference: ''
          cp ${reference}/beam.out "$out/"
          cp ${reference}/beam.stderr beam.stderr
          test ! -s beam.stderr || { cat beam.stderr >&2; exit 1; }
        '';
      });
      scriptWith = compare: { name, fixture, entry }: compare name ''
        timeout 120 elixir -r ${fixture} \
          -e '${entry}()' > "$out/beam.out" 2> "$out/beam.stderr"
      '';
      compareReferenceWith = { copy, environment ? {}, flags ? "+S 2:2" }: name: commands: checks:
        let
          env = environment // pkgs.lib.optionalAttrs (flags != null) { ERL_FLAGS = flags; };
          reference = pkgs.runCommand "exnative-${name}-reference" (env // {
            nativeBuildInputs = [ elixir beam.erlang ];
            LANG = "C.UTF-8";
          }) ''
            mkdir "$out"
            ${commands}
          '';
        in pkgs.runCommand "exnative-${name}-evidence" (env // {
          nativeBuildInputs = [ pkgs.jq ];
          LANG = "C.UTF-8";
          passthru = { inherit reference; };
        }) ''
          mkdir "$out"
          ${copy reference}
          ${checks}
        '';
      # Render the same cases twice. Only the native checks depend on
      # the applications, so each scheduler count has one shared oracle.
      taskEvidence = { name, cases, compiled ? false }: checks:
        assert cases != [];
        assert pkgs.lib.allUnique (map (c: c.label) cases);
        let
          each = render: pkgs.lib.concatMapStringsSep "\n" render cases;
          oracle = if compiled then ''
            mkdir -p "$out/$label-beam"
            ERL_FLAGS="+S 1:1" timeout 120 elixirc -o "$out/$label-beam" "$source" \
              > "$out/$label-compile.stdout" 2> "$out/$label-compile.stderr"
            test ! -s "$out/$label-compile.stderr"
            args=(-pa "$out/$label-beam")
          '' else ''
            args=(-r "$source")
          '';
        in compareCorpusWith null name ''
          reference_workers() {
            local label=$1 source=$2 entry=$3
            local -a args
            ${oracle}
            for workers in 1 2 4; do
              prefix="$out/$label$workers"
              ERL_FLAGS="+S $workers:$workers" timeout 120 elixir "''${args[@]}" -e "$entry" \
                > "$prefix.beam" 2> "$prefix.beam.stderr"
            done
          }
          ${each (c: ''reference_workers "${c.label}" ${c.fixture} '${c.entry}()' '')}
        '' ''
          compare_workers() {
            local label=$1 binary=$2 completion=$3
            for workers in 1 2 4; do
              prefix="$out/$label$workers"
              test ! -s "$prefix.beam.stderr"
              if [[ -n "$completion" ]]; then
                test "$(tail -n 1 "$prefix.beam")" = "$completion"
              fi
              if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$binary" \
                > "$prefix.native" 2> "$prefix.native.stderr" || [[ -s "$prefix.native.stderr" ]]; then
                cat "$prefix.native.stderr" >&2
                exit 1
              fi
              diff -u "$prefix.beam" "$prefix.native"
            done
          }
          ${each (c: ''compare_workers "${c.label}" ${c.app} "${c.completion or ""}"'')}
          ${checks}
        '';
      referenceEvidence = { name, fixture, entry, app, adapters }:
        let
          required = pkgs.lib.concatMapStringsSep " and "
            (adapter: "has(${builtins.toJSON adapter})") adapters;
        in assert adapters != [];
        compareReference name ''
          timeout 120 elixir -r ${fixture} \
            -e '${entry}()' > "$out/beam.out"
        '' ''
          timeout 120 env -i PATH=/unavailable ${app} > "$out/native.out"
          diff -u "$out/beam.out" "$out/native.out"
          report=${app.src}/reachability.json
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | ${required})
          ' "$report"
          cp "$report" "$out/reachability.json"
        '';
      stringSplitOptionsEvidence = referenceEvidence {
        name = "string-split-options";
        fixture = ./tests/stdlib/prerequisites/string_split_options.ex;
        entry = "NativeStringSplitOptionsContract.main";
        app = stringSplitOptionsApp;
        adapters = [ "String.split/3" "binary.compile_pattern/1" ];
      };
      processHibernateApp = applicationTargetWith "actor" ./tests/stdlib/native "process_hibernate"
        "NativeHibernateContract.main/0" { actorVendor = actorBigintVendor; };
      processHibernateRoot = applicationTargetWith "actor" ./tests/stdlib/native "process_hibernate"
        "NativeRootHibernate.main/0" { actorVendor = actorBigintVendor; };
      processInfoApp = applicationTargetWith "actor" ./tests/stdlib/native "process_info"
        "NativeProcessInfoContract.main/0" { actorVendor = actorBigintVendor; };
      processInfoAccounting = applicationTargetWith "actor" ./tests/stdlib/native "process_info"
        "NativeProcessInfoContract.accounting/0" { actorVendor = actorBigintVendor; };
      processInfoAliases = applicationTargetWith "actor" ./tests/stdlib/native "process_info"
        "NativeProcessInfoContract.aliases/0" { actorVendor = actorBigintVendor; };
      processMonitorInformationApp = applicationTargetWith "actor" ./tests/stdlib/native "process_monitor_information"
        "NativeProcessMonitorInformationContract.main/0" { actorVendor = actorBigintVendor; };
      processGroupLeaderApp = applicationTargetWith "actor" ./tests/stdlib/native "process_group_leader"
        "NativeProcessGroupLeaderContract.main/0" { actorVendor = actorBigintVendor; };
      directGroupLeaderApp = applicationTargetWith "actor" ./tests/stdlib/native "process_group_leader"
        "NativeProcessGroupLeaderContract.direct/0" { actorVendor = actorBigintVendor; };
      actorMapKeysApp = applicationTargetWith "actor" ./tests/stdlib/native "actor_map_keys"
        "NativeActorMapKeysContract.main/0" { actorVendor = actorBigintVendor; };
      actorMapKeysEvidence = taskEvidence {
        name = "actor-map-keys";
        cases = [{
          label = "";
          fixture = ./tests/stdlib/native/actor_map_keys.ex;
          entry = "NativeActorMapKeysContract.main";
          app = actorMapKeysApp;
        }];
      } ''
        report=${actorMapKeysApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("Map.put/3") and has("Map.get/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      processInfoEvidence = compareReferenceWith {
        copy = reference: ''cp -R --no-preserve=mode ${reference}/. "$out/"'';
      } "process-info" ''
        timeout 120 elixir -r ${./tests/stdlib/native/process_info.ex} \
          -e 'NativeProcessInfoContract.main()' > "$out/beam.out"
        timeout 120 elixir -r ${./tests/stdlib/native/process_info.ex} \
          -e 'NativeProcessInfoContract.aliases()' > "$out/beam-aliases.out"
        timeout 120 elixir -r ${./tests/stdlib/native/process_group_leader.ex} \
          -e 'NativeProcessGroupLeaderContract.direct()' > "$out/beam-direct-group-leader.out"
        for workers in 1 2 4; do
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir -r ${./tests/stdlib/native/process_hibernate.ex} \
            -e 'NativeHibernateContract.main()' > "$out/hibernate-beam-$workers.out"
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir -r ${./tests/stdlib/native/process_hibernate.ex} \
            -e 'NativeRootHibernate.observe()' > "$out/wake-beam-$workers.out"
          prefix="$out/monitors-$workers"
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir -r ${./tests/stdlib/native/process_monitor_information.ex} \
            -e 'NativeProcessMonitorInformationContract.main()' > "$prefix.beam" 2> "$prefix.beam.stderr"
          prefix="$out/group-leader-$workers"
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir -r ${./tests/stdlib/native/process_group_leader.ex} \
            -e 'NativeProcessGroupLeaderContract.main()' > "$prefix.beam" 2> "$prefix.beam.stderr"
        done
      '' ''
        printf '{true, true, true}\n{true, true}\n' > accounting.expected
        for workers in 1 2 4; do
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processInfoAccounting} > "$out/accounting-$workers.out"
          diff -u accounting.expected "$out/accounting-$workers.out"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processInfoApp} > "$out/native-$workers.out"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processHibernateApp} \
            > "$out/hibernate-native-$workers.out"
          diff -u "$out/hibernate-beam-$workers.out" "$out/hibernate-native-$workers.out"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processHibernateRoot} \
            > "$out/wake-native-$workers.out"
          diff -u "$out/wake-beam-$workers.out" "$out/wake-native-$workers.out"
          grep -Fx '{NativeWakeTarget, true}' "$out/wake-native-$workers.out"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processInfoAliases} > "$out/native-aliases-$workers.out"
          diff -u "$out/beam.out" "$out/native-$workers.out"
          diff -u "$out/beam-aliases.out" "$out/native-aliases-$workers.out"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${directGroupLeaderApp} \
            > "$out/native-direct-group-leader-$workers.out"
          diff -u "$out/beam-direct-group-leader.out" "$out/native-direct-group-leader-$workers.out"
          prefix="$out/monitors-$workers"
          test ! -s "$prefix.beam.stderr"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processMonitorInformationApp} \
            > "$prefix.native" 2> "$prefix.native.stderr"
          test ! -s "$prefix.native.stderr"
          diff -u "$prefix.beam" "$prefix.native"
          prefix="$out/group-leader-$workers"
          test ! -s "$prefix.beam.stderr"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processGroupLeaderApp} \
            > "$prefix.native" 2> "$prefix.native.stderr"
          test ! -s "$prefix.native.stderr"
          diff -u "$prefix.beam" "$prefix.native"
        done
        for report in ${processInfoApp.src}/reachability.json ${processInfoAliases.src}/reachability.json; do
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("erlang.process_info/2") and has("Process.info/2") and
              has("erlang.processes/0") and has("erlang.registered/0") and
              has("erlang.register/2") and has("erlang.whereis/1"))
          ' "$report"
        done
        jq -e '(.adapters | has("erlang.hibernate/3")) and (.capabilities | has("actor-hibernate"))' ${processHibernateApp.src}/reachability.json
        mkdir -p "$out/hibernate"
        cp ${processHibernateApp.src}/reachability.json "$out/hibernate/reachability.json"
        jq -e '(.adapters | has("erlang.process_flag/3")) and (.capabilities | has("actor-saved-calls"))' ${processInfoApp.src}/reachability.json
        jq -e '.adapters | has("Process.info/1") and has("erlang.process_info/1")' ${processInfoApp.src}/reachability.json
        jq -e '.functions | has("Keyword.get/2") and has("Keyword.get/3")' ${processInfoApp.src}/reachability.json
        cp ${processInfoApp.src}/reachability.json "$out/reachability.json"
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.process_info/2") and has("Process.info/2") and
            has("erlang.monitor/2") and has("erlang.demonitor/2"))
        ' ${processMonitorInformationApp.src}/reachability.json
        mkdir "$out/monitors"
        cp ${processMonitorInformationApp.src}/reachability.json "$out/monitors/reachability.json"
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.group_leader/0") and has("erlang.group_leader/2") and
            has("Process.group_leader/2") and has("erlang.process_info/2") and has("Process.info/2"))
        ' ${processGroupLeaderApp.src}/reachability.json
        mkdir "$out/group-leader"
        cp ${processGroupLeaderApp.src}/reachability.json "$out/group-leader/reachability.json"
      '';
      processSpawnApp = applicationTargetWith "actor" ./tests/stdlib/native "spawn_options"
        "NativeSpawnOptionsContract.main/0" { actorVendor = actorBigintVendor; };
      processSpawnEvidence = stdoutScriptEvidence {
        name = "process-spawn";
        fixture = ./tests/stdlib/native/spawn_options.ex;
        entry = "NativeSpawnOptionsContract.main";
      } ''
        for workers in 1 2 4; do
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processSpawnApp} > "$out/native-$workers.out"
          diff -u "$out/beam.out" "$out/native-$workers.out"
        done
        report=${processSpawnApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.spawn_opt/2") and has("erlang.spawn_opt/4"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      uniqueIntegerNative = applicationTargetWith "native" ./tests/stdlib/native "unique_integer"
        "NativeUniqueIntegerContract.sequential/0" { };
      uniqueIntegerActors = applicationTargetWith "actor" ./tests/stdlib/native "unique_integer"
        "NativeUniqueIntegerContract.actors/0" { actorVendor = actorBigintVendor; };
      uniqueIntegerEvidence = compareReference "unique-integer" ''
        timeout 120 elixir -r ${./tests/stdlib/native/unique_integer.ex} \
          -e 'NativeUniqueIntegerContract.sequential()' > "$out/beam-native.out"
        timeout 120 elixir -r ${./tests/stdlib/native/unique_integer.ex} \
          -e 'NativeUniqueIntegerContract.actors()' > "$out/beam-actor.out"
      '' ''
        timeout 120 env -i PATH=/unavailable ${uniqueIntegerNative} > "$out/native.out"
        diff -u "$out/beam-native.out" "$out/native.out"
        for workers in 1 2 4; do
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${uniqueIntegerActors} > "$out/actor-$workers.out"
          diff -u "$out/beam-actor.out" "$out/actor-$workers.out"
        done
        for report in ${uniqueIntegerNative.src}/reachability.json ${uniqueIntegerActors.src}/reachability.json; do
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("erlang.unique_integer/0") and has("erlang.unique_integer/1"))
          ' "$report"
        done
        cp ${uniqueIntegerNative.src}/reachability.json "$out/reachability.json"
      '';
      tupleUpdateApp = applicationFor ./tests/stdlib/native "dynamic_setelement"
        "NativeTupleUpdateContract.main/0" bigintVendor;
      # Preserve the distinction between an empty argv and a single
      # empty argument. Emit the same argument vectors for both runtimes.
      argumentEvidence = { name, fixture, entry, cases, limit ? "" }: run: checks:
        assert cases != [];
        assert pkgs.lib.allUnique (map (c: c.label) cases);
        let
          each = render: pkgs.lib.concatMapStringsSep "\n"
            (c: render c.label (pkgs.lib.escapeShellArgs c.args)) cases;
        in compareReferenceWith {
          copy = reference: ''cp -R --no-preserve=mode ${reference} reference'';
        } name (each (label: args: ''
          ${limit}elixir -r ${fixture} -e '${entry}()' -- ${args} > "$out/${label}"
        '')) ''
          ${each run}
          ${checks}
        '';
      unicodeImproperEvidence = argumentEvidence {
        name = "unicode-improper";
        fixture = ./tests/stdlib/prerequisites/unicode_improper.ex;
        entry = "UnicodeImproperContract.main";
        cases = map (label: { inherit label; args = [ label ]; }) [ "valid" "malformed" "bad-tail" ];
        limit = "timeout 120 ";
      } (label: args: ''
        cp reference/${label} "$out/beam-${label}.out"
        timeout 120 env -i PATH=/unavailable ${unicodeImproperApp} ${args} > "$out/native-${label}.out"
        diff -u "$out/beam-${label}.out" "$out/native-${label}.out"
      '') ''
        timeout 120 env -i PATH=/unavailable ${unicodeStringBare}
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("String.to_charlist/1"))' ${unicodeStringBare.src}/reachability.json
        cp ${unicodeImproperApp.src}/reachability.json "$out/reachability.json"
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("unicode.characters_to_binary/1") and has("unicode.characters_to_binary/3") and
            has("unicode.characters_to_list/1") and has("IO.chardata_to_string/1") and
            has("List.to_string/1") and has("List.to_charlist/1") and
            has("String.to_charlist/1"))' "$out/reachability.json"
      '';
      binaryAtomEvidence = compareReference "binary-atom" ''
        ${compileReference "beam-atoms" ./tests/stdlib/prerequisites/binary_atoms.ex "incompatible types given to String.to_atom/1"}
        timeout 120 elixir -pa beam-atoms -e 'BinaryAtomContract.main()' -- native_binary_default_中 > "$out/beam.out"
        timeout 120 elixir -pa beam-atoms -e 'BinaryAtomContract.actor()' > "$out/beam-actor.out"
      '' ''
        timeout 120 env -i PATH=/unavailable ${binaryAtomApp} native_binary_default_中 > "$out/native.out"
        diff -au "$out/beam.out" "$out/native.out"
        timeout 120 env -i PATH=/unavailable ${binaryAtomBare}
        timeout 120 env -i PATH=/unavailable ${binaryAtomActor} > "$out/actor.out"
        diff -u "$out/beam-actor.out" "$out/actor.out"
        for report in ${binaryAtomApp.src}/reachability.json ${binaryAtomBare.src}/reachability.json ${binaryAtomActor.src}/reachability.json; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' "$report"
        done
        cp ${binaryAtomApp.src}/reachability.json "$out/reachability.json"
        jq -e '.adapters | has("erlang.binary_to_atom/1") and has("erlang.binary_to_atom/2") and
          has("erlang.binary_to_existing_atom/1") and has("erlang.binary_to_existing_atom/2") and
          has("String.to_atom/1") and has("String.to_existing_atom/1")' "$out/reachability.json"
      '';
      strictFloatEvidence = compareReference "strict-float" ''
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/float_conversions.ex} \
          -e 'FloatConversionContract.main()' > "$out/beam.out"
      '' ''
        timeout 120 env -i PATH=/unavailable ${strictFloatApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        timeout 120 env -i PATH=/unavailable ${strictFloatBare}
        timeout 120 env -i PATH=/unavailable ${strictFloatListBare}
        for report in ${strictFloatApp.src}/reachability.json ${strictFloatBare.src}/reachability.json ${strictFloatListBare.src}/reachability.json; do
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' "$report"
        done
        cp ${strictFloatApp.src}/reachability.json "$out/reachability.json"
        jq -e '.adapters | has("erlang.binary_to_float/1") and has("String.to_float/1") and
          has("erlang.list_to_float/1") and has("List.to_float/1") and has("Float.parse/1")' "$out/reachability.json"
      '';
      tupleUpdateEvidence = referenceEvidence {
        name = "tuple-update";
        fixture = ./tests/stdlib/native/dynamic_setelement.ex;
        entry = "NativeTupleUpdateContract.main";
        app = tupleUpdateApp;
        adapters = [ "erlang.setelement/3" "Kernel.put_elem/3" ];
      };
      systemInformationApp = applicationWith ./tests/stdlib/native "system_information"
        "NativeSystemInformationContract.main/0" { cargoVendor = bigintVendor; pcre2 = regexPcre2.out; };
      systemInformationActor = applicationTargetWith "actor" ./tests/stdlib/native "system_information"
        "NativeSystemInformationContract.actor/0" { actorVendor = actorBigintVendor; pcre2 = regexPcre2.out; };
      systemInformationEvidence = let
        schedules = "1:1 2:1 4:2 4:4";
      in compareReferenceWith {
        flags = null;
        copy = reference: ''cp ${reference}/beam* "$out/"'';
      } "system-information" ''
        ERL_FLAGS="+S 1:1" timeout 120 elixir -r ${./tests/stdlib/native/system_information.ex} \
          -e 'NativeSystemInformationContract.main()' > "$out/beam.out"
        for counts in ${schedules}; do
          ERL_FLAGS="+S $counts" timeout 120 elixir -r ${./tests/stdlib/native/system_information.ex} \
            -e 'NativeSystemInformationContract.actor()' > "$out/beam-$counts.out"
        done
      '' ''
        timeout 120 env -i PATH=/unavailable ${systemInformationApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        for counts in ${schedules}; do
          timeout 120 env -i PATH=/unavailable ERL_FLAGS="+S $counts" ${systemInformationActor} > "$out/actor-$counts.out"
          diff -u "$out/beam-$counts.out" "$out/actor-$counts.out"
        done
        for report in ${systemInformationApp.src}/reachability.json ${systemInformationActor.src}/reachability.json; do
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("erlang.system_info/1") and has("System.endianness/0") and
              has("System.otp_release/0") and has("System.schedulers/0") and has("System.schedulers_online/0") and
              has("re.version/0") and has("Regex.version/0"))
          ' "$report"
        done
        cp ${systemInformationApp.src}/reachability.json "$out/reachability.json"
      '';
      operatingSystemProcessIdApp = applicationFor ./tests/stdlib/native "os_process_id"
        "NativeOperatingSystemProcessIdContract.main/0" null;
      operatingSystemProcessIdActor = applicationTargetWith "actor" ./tests/stdlib/native
        "os_process_id" "NativeOperatingSystemProcessIdContract.actor/0" { inherit actorVendor; };
      operatingSystemProcessIdEvidence = pkgs.runCommand "exnative-os-process-id-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir "$out"
        source=${./tests/stdlib/native/os_process_id.ex}
        for entry in main actor; do
          timeout 120 bash -c 'exec elixir -r "$1" -e "NativeOperatingSystemProcessIdContract.$2()" -- "$$"' \
            elixir "$source" "$entry" > "$out/beam-$entry.out"
        done
        timeout 120 bash -c 'exec env -i PATH=/unavailable "$1" "$$"' \
          native ${operatingSystemProcessIdApp} > "$out/native-main.out"
        for workers in 1 2 4; do
          timeout 120 bash -c 'exec env -i PATH=/unavailable EXN_WORKER_THREADS="$2" "$1" "$$"' \
            actor ${operatingSystemProcessIdActor} "$workers" > "$out/native-actor-$workers.out"
          diff -u "$out/beam-actor.out" "$out/native-actor-$workers.out"
        done
        printf '%s\n' true true true | diff -u - "$out/native-main.out"
        printf '%s\n' true true true true | diff -u - "$out/beam-actor.out"
        diff -u "$out/beam-main.out" "$out/native-main.out"
        for report in ${operatingSystemProcessIdApp.src}/reachability.json ${operatingSystemProcessIdActor.src}/reachability.json; do
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("os.getpid/0") and has("System.pid/0") and has("System.get_pid/0"))
          ' "$report"
        done
      '';
      localNodeApp = applicationFor ./tests/stdlib/native "local_nodes"
        "NativeLocalNodeContract.main/0" null;
      localNodeEvidence = stdoutScriptEvidence {
        name = "local-node";
        fixture = ./tests/stdlib/native/local_nodes.ex;
        entry = "NativeLocalNodeContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${localNodeApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        report=${localNodeApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.node/0") and has("erlang.is_alive/0") and
            has("erlang.nodes/0") and has("erlang.nodes/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      iodataApp = applicationFor ./tests/stdlib/native "iodata"
        "NativeIodataContract.main/0" bigintVendor;
      iodataEvidence = referenceEvidence {
        name = "iodata";
        fixture = ./tests/stdlib/native/iodata.ex;
        entry = "NativeIodataContract.main";
        app = iodataApp;
        adapters = [ "IO.iodata_to_binary/1" "erlang.iolist_size/1" ];
      };
      operatingSystemClockApp = applicationFor ./tests/stdlib/native "os_clock"
        "NativeOperatingSystemClockContract.main/0" bigintVendor;
      operatingSystemClockEvidence = pkgs.runCommand "exnative-os-clock-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir "$out"
        timeout 120 elixir -r ${./tests/stdlib/native/os_clock.ex} \
          -e 'NativeOperatingSystemClockContract.main()' > "$out/beam.out"
        timeout 120 env -i PATH=/unavailable ${operatingSystemClockApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        report=${operatingSystemClockApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("os.system_time/0") and has("os.system_time/1") and
            has("erlang.convert_time_unit/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      portableTermHashApp = applicationFor ./tests/stdlib/native "portable_term_hash"
        "NativePortableTermHashContract.main/0" bigintVendor;
      portableTermHashEvidence = referenceEvidence {
        name = "portable-term-hash";
        fixture = ./tests/stdlib/native/portable_term_hash.ex;
        entry = "NativePortableTermHashContract.main";
        app = portableTermHashApp;
        adapters = [ "erlang.phash2/1" "erlang.phash2/2" ];
      };
      registryUniqueApp = applicationTargetWith "actor" ./tests/stdlib/native "registry_unique"
        "NativeUniqueRegistryContract.main/0" { actorVendor = actorBigintVendor; };
      registryDuplicateApp = applicationTargetWith "actor" ./tests/stdlib/native "registry_duplicate"
        "NativeDuplicateRegistryContract.main/0" { actorVendor = actorBigintVendor; };
      registryKeyPartitionApp = applicationTargetWith "actor" ./tests/stdlib/native "registry_key_partition"
        "NativeKeyPartitionedRegistryContract.main/0" { actorVendor = actorBigintVendor; };
      registryKeyPartitionEvidence = scriptEvidence {
        name = "registry-key-partition";
        fixture = ./tests/stdlib/native/registry_key_partition.ex;
        entry = "NativeKeyPartitionedRegistryContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        for workers in 1 2 4; do
          if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${registryKeyPartitionApp} \
            > "$out/native-$workers.out" 2> "$out/native-$workers.stderr" ||
            [[ -s "$out/native-$workers.stderr" ]]; then
            cat "$out/native-$workers.stderr" >&2
            exit 1
          fi
          diff -u "$out/beam.out" "$out/native-$workers.out"
        done
        report=${registryKeyPartitionApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.capabilities | has("registry-mfa-dispatch")) and
          (.adapters | has("Registry.start_link/1") and has("Registry.register/3") and
           has("Registry.keys/2") and has("Registry.dispatch/4") and has("Registry.unregister_match/3") and
           has("Registry.count_select/2") and has("Registry.select/2") and has("erlang.phash2/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      registryDuplicateEvidence = quietScriptEvidence {
        name = "registry-duplicate";
        fixture = ./tests/stdlib/native/registry_duplicate.ex;
        entry = "NativeDuplicateRegistryContract.main";
      } ''
        for workers in 1 2 4; do
          if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${registryDuplicateApp} \
            > "$out/native-$workers.out" 2> "$out/native-$workers.stderr" ||
            [[ -s "$out/native-$workers.stderr" ]]; then
            cat "$out/native-$workers.stderr" >&2
            exit 1
          fi
          diff -u "$out/beam.out" "$out/native-$workers.out"
        done
        report=${registryDuplicateApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("Registry.start_link/1") and has("Registry.register/3") and
           has("Registry.keys/2") and has("Registry.lookup/2") and has("Registry.values/3") and
           has("Registry.unregister/2") and has("Registry.unregister_match/3") and
           has("Registry.count_match/3") and has("Registry.count_select/2") and has("Registry.select/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      registryCleanupApp = applicationTargetWith "actor" ./tests/stdlib/native "registry_cleanup"
        "NativeRegistryCleanupContract.main/0" { actorVendor = actorBigintVendor; };
      registryLockApp = applicationTargetWith "actor" ./tests/stdlib/native "registry_lock"
        "NativeRegistryLockContract.main/0" { actorVendor = actorBigintVendor; };
      registryTypedLockApp = applicationTargetWith "actor" ./tests/stdlib/native "registry_typed_locks"
        "NativeRegistryTypedLockContract.main/0" { actorVendor = actorBigintVendor; };
      registryTypedLockEvidence = compareCorpusWith null "registry-typed-lock" ''
        for workers in 1 2 4; do
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
            -r ${./tests/stdlib/native/registry_typed_locks.ex} \
            -e 'NativeRegistryTypedLockContract.main()' > "$out/beam-$workers.out" 2> "$out/beam-$workers.stderr"
        done
      '' ''
        for workers in 1 2 4; do
          test ! -s "$out/beam-$workers.stderr"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${registryTypedLockApp} \
            > "$out/native-$workers.out" 2> "$out/native-$workers.stderr"
          test ! -s "$out/native-$workers.stderr"
          diff -u "$out/beam-$workers.out" "$out/native-$workers.out"
        done
        report=${registryTypedLockApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("Registry.lock/3") and has("erlang.phash2/2") and
           has("exnative_bif.registry_lock_identity/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      taskLifecycleApp = applicationTargetWith "actor" ./tests/stdlib/native "task_lifecycle"
        "NativeTaskLifecycleContract.main/0" { actorVendor = actorBigintVendor; };
      taskStartContextApp = applicationTargetWith "actor" ./tests/stdlib/native "task_start_context"
        "NativeTaskStartContextContract.main/0" { actorVendor = actorBigintVendor; };
      taskStartContextEvidence = compareCorpus "task-start-context" ''
        for workers in 1 2 4; do
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir -r ${./tests/stdlib/native/task_start_context.ex} \
            -e 'NativeTaskStartContextContract.main()' > "$out/beam-$workers.out" 2> "$out/beam-$workers.stderr"
        done
      '' ''
        for workers in 1 2 4; do
          test "$(tail -n 1 "$out/beam-$workers.out")" = completed
          test ! -s "$out/beam-$workers.stderr"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${taskStartContextApp} \
            > "$out/native-$workers.out" 2> "$out/native-$workers.stderr"
          cmp "$out/beam-$workers.out" "$out/native-$workers.out"
          cmp "$out/beam-$workers.stderr" "$out/native-$workers.stderr"
        done
        report=${taskStartContextApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Task.start/1") and has("Task.start/3") and
            has("Task.start_link/1") and has("Task.start_link/3") and has("Task.child_spec/1")) and
          (.adapters | has("erlang.fun_info_mfa/1") and has("erlang.get/1") and
            has("Process.put/2") and has("erlang.apply/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      taskLifecycleEvidence = scriptEvidence {
        name = "task-lifecycle";
        fixture = ./tests/stdlib/native/task_lifecycle.ex;
        entry = "NativeTaskLifecycleContract.main";
      } ''
        test ! -s "$out/beam.stderr"
        for workers in 1 2 4; do
          if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${taskLifecycleApp} \
            > "$out/native-$workers.out" 2> "$out/native-$workers.stderr" ||
            [[ -s "$out/native-$workers.stderr" ]]; then
            cat "$out/native-$workers.stderr" >&2
            exit 1
          fi
          diff -u "$out/beam.out" "$out/native-$workers.out"
        done
        report=${taskLifecycleApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Task.async/1") and has("Task.completed/1")) and
          (.adapters | has("erlang.monitor/3") and has("erlang.demonitor/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      recursiveActorExitApp = applicationTargetWith "actor" ./tests/stdlib/native "recursive_actor_exit"
        "NativeRecursiveExitChain.main/0" { actorVendor = actorBigintVendor; };
      recursiveExitInspectionApp = applicationTargetWith "actor" ./tests/stdlib/native "recursive_exit_value"
        "NativeRecursiveExitValue.main/0" { actorVendor = actorBigintVendor; };
      recursiveExitJoinApp = applicationTargetWith "actor" ./tests/stdlib/native "recursive_exit_join"
        "NativeRecursiveExitJoinContract.main/0" { actorVendor = actorBigintVendor; };
      taskAwaitApp = applicationTargetWith "actor" ./tests/stdlib/native "task_await"
        "NativeTaskAwaitContract.main/0" { actorVendor = actorBigintVendor; };
      taskAwaitManyApp = applicationTargetWith "actor" ./tests/stdlib/native "task_await_many"
        "NativeTaskAwaitManyContract.main/0" { actorVendor = actorBigintVendor; };
      taskShutdownApp = applicationTargetWith "actor" ./tests/stdlib/native "task_shutdown"
        "NativeTaskShutdownContract.main/0" { actorVendor = actorBigintVendor; };
      pinnedMessagePayloadApp = applicationTargetWith "actor" ./tests/stdlib/native "pinned_message_payload"
        "NativePinnedMessagePayload.main/0" { actorVendor = actorBigintVendor; };
      taskAwaitEvidence = taskEvidence {
        name = "task-await";
        cases = [
          { label = "await-"; fixture = ./tests/stdlib/native/task_await.ex;
            entry = "NativeTaskAwaitContract.main"; app = taskAwaitApp; }
          { label = "await-many-"; fixture = ./tests/stdlib/native/task_await_many.ex;
            entry = "NativeTaskAwaitManyContract.main"; app = taskAwaitManyApp; }
          { label = "shutdown-"; fixture = ./tests/stdlib/native/task_shutdown.ex;
            entry = "NativeTaskShutdownContract.main"; app = taskShutdownApp; }
          { label = "pinned-message-"; fixture = ./tests/stdlib/native/pinned_message_payload.ex;
            entry = "NativePinnedMessagePayload.main"; app = pinnedMessagePayloadApp; }
          { label = "recursive-exit-"; fixture = ./tests/stdlib/native/recursive_actor_exit.ex;
            entry = "NativeRecursiveExitChain.main"; app = recursiveActorExitApp; }
          { label = "inspect-exit-"; fixture = ./tests/stdlib/native/recursive_exit_value.ex;
            entry = "NativeRecursiveExitValue.main"; app = recursiveExitInspectionApp; }
          { label = "join-exit-"; fixture = ./tests/stdlib/native/recursive_exit_join.ex;
            entry = "NativeRecursiveExitJoinContract.main"; app = recursiveExitJoinApp; }
        ];
      } ''
        grep -Fx 'received both wrappers and the original reason' "$out/recursive-exit-1.beam"
        report=${taskAwaitApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Task.async/1") and has("Task.completed/1") and
           has("Task.await/1") and has("Task.await/2")) and
          (.adapters | has("erlang.monitor/3") and has("erlang.demonitor/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
          ${recursiveActorExitApp.src}/reachability.json
        cp ${recursiveActorExitApp.src}/reachability.json "$out/recursive-exit.reachability.json"
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
          ${recursiveExitInspectionApp.src}/reachability.json
        cp ${recursiveExitInspectionApp.src}/reachability.json "$out/inspect-exit.reachability.json"
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
          ${recursiveExitJoinApp.src}/reachability.json
        mkdir "$out/join-exit"
        cp ${recursiveExitJoinApp.src}/reachability.json "$out/join-exit/reachability.json"
        report=${taskAwaitManyApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Task.await_many/1") and has("Task.await_many/2"))
        ' "$report"
        mkdir "$out/await-many"
        cp "$report" "$out/await-many/reachability.json"
        report=${taskShutdownApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Task.shutdown/1") and has("Task.shutdown/2"))
        ' "$report"
        mkdir "$out/shutdown"
        cp "$report" "$out/shutdown/reachability.json"
        report=${pinnedMessagePayloadApp.src}/reachability.json
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' "$report"
        mkdir "$out/pinned-message"
        cp "$report" "$out/pinned-message/reachability.json"
      '';
      taskYieldIgnoreApp = applicationTargetWith "actor" ./tests/stdlib/native "task_yield_ignore"
        "NativeTaskYieldIgnoreContract.main/0" { actorVendor = actorBigintVendor; };
      taskYieldManyApp = applicationTargetWith "actor" ./tests/stdlib/native "task_yield_many"
        "NativeTaskYieldManyContract.main/0" { actorVendor = actorBigintVendor; ryu = floatShort; };
      taskYieldIgnoreEvidence = taskEvidence {
        name = "task-yield-ignore";
        compiled = true;
        cases = [
          { label = ""; fixture = ./tests/stdlib/native/task_yield_ignore.ex;
            entry = "NativeTaskYieldIgnoreContract.main"; app = taskYieldIgnoreApp; }
          { label = "many-"; fixture = ./tests/stdlib/native/task_yield_many.ex;
            entry = "NativeTaskYieldManyContract.main"; app = taskYieldManyApp; completion = "completed"; }
        ];
      } ''
        report=${taskYieldIgnoreApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Task.yield/1") and has("Task.yield/2") and has("Task.ignore/1")) and
          (.adapters | has("erlang.monitor/3") and has("erlang.demonitor/2") and has("erlang.unlink/1"))
        ' "$report"
        cp "$report" "$out/reachability.json"
        report=${taskYieldManyApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Task.yield_many/1") and has("Task.yield_many/2") and
           has("Task.ignore/1") and has("Task.shutdown/2"))
        ' "$report"
        mkdir "$out/many"
        cp "$report" "$out/many/reachability.json"
      '';
      standardInputEvidence =
        let
          workerCounts = "1 2 4";
          entries = {
            main = standardInputApp;
            malformed = malformedInputApp;
            buffer_boundary = inputBufferBoundaryApp;
            public_reads = publicReadsApp;
          };
          # Each run gets fresh pipes. Verify scheduler progress before
          # providing input to the waiting reader in both runtimes.
          coordinator = ''
            coordinated_input() {
              label=$1
              shift
              mkdir "$label"
              mkfifo "$label/input" "$label/output"
              exec 3<> "$label/input"
              exec 4<> "$label/output"
              "$@" < "$label/input" > "$label/output" 2> "$out/$label.stderr" 3>&- 4>&- &
              child=$!
              IFS= read -r -t 120 first <&4
              IFS= read -r -t 120 second <&4
              printf '%s\n' "$first" "$second" | LC_ALL=C sort > "$out/$label.ready"
              diff -u <(printf 'input requested\nscheduler available\n') "$out/$label.ready"
              printf 'answer\n' >&3
              IFS= read -r -t 120 result <&4
              printf '%s\n' "$result" > "$out/$label.reply"
              wait "$child"
              exec 3>&- 4>&-
              test ! -s "$out/$label.stderr"
            }
          '';
        in compareCorpus "standard-input" ''
          printf 'aéBC\r\nλxy\nlast\r\nZ' > "$out/main.input"
          printf '\303(\377xx\n' > "$out/malformed.input"
          printf '%1023s🧪\r\n' "" > "$out/buffer_boundary.input"
          printf 'éxY\r\nlast\né' > "$out/public_reads.input"
          for entry in ${builtins.concatStringsSep " " (builtins.attrNames entries)}; do
            prefix="$out/$entry"
            timeout 120 elixir -r ${./tests/stdlib/prerequisites/standard_input.ex} \
              -e "NativeStandardInputContract.$entry()" < "$prefix.input" \
              > "$prefix.beam" 2> "$prefix.beam.stderr"
            test ! -s "$prefix.beam.stderr"
          done
          ${coordinator}
          mkdir "$out/process-io-input"
          mkdir "$out/process-io-read-eof"
          for workers in ${workerCounts}; do
            ERL_FLAGS="+S $workers:$workers" coordinated_input "beam-$workers" timeout 120 elixir \
              -r ${./tests/stdlib/prerequisites/standard_input.ex} -e 'NativeStandardInputContract.actors()'
            prefix="$out/process-io-input/$workers"
            ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
              -r ${./tests/stdlib/prerequisites/process_io_input.ex} \
              -e 'NativeProcessIOInputContract.main()' > "$prefix.beam" 2> "$prefix.beam.stderr"
            test ! -s "$prefix.beam.stderr"
            prefix="$out/process-io-read-eof/$workers"
            ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
              -r ${./tests/stdlib/prerequisites/process_io_read_eof.ex} \
              -e 'NativeProcessIOReadEofContract.main()' > "$prefix.beam" 2> "$prefix.beam.stderr"
            test ! -s "$prefix.beam.stderr"
          done
        '' ''
          ${pkgs.lib.concatStringsSep "\n" (pkgs.lib.mapAttrsToList (entry: app: ''
            prefix="$out/${entry}"
            timeout 120 env -i PATH=/unavailable ${app} < "$prefix.input" \
              > "$prefix.native" 2> "$prefix.native.stderr"
            test ! -s "$prefix.native.stderr"
            diff -u "$prefix.beam" "$prefix.native"
          '') entries)}
          ${coordinator}
          for workers in ${workerCounts}; do
            coordinated_input "native-$workers" timeout 120 env -i PATH=/unavailable \
              EXN_WORKER_THREADS="$workers" ${actorInputApp}
            diff -u "$out/beam-$workers.reply" "$out/native-$workers.reply"
            prefix="$out/process-io-input/$workers"
            if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processIOInputApp} \
              > "$prefix.native" 2> "$prefix.native.stderr" || [[ -s "$prefix.native.stderr" ]]; then
              cat "$prefix.native.stderr" >&2
              exit 1
            fi
            diff -u "$prefix.beam" "$prefix.native"
            prefix="$out/process-io-read-eof/$workers"
            if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processIOReadEofApp} \
              > "$prefix.native" 2> "$prefix.native.stderr" || [[ -s "$prefix.native.stderr" ]]; then
              cat "$prefix.native.stderr" >&2
              exit 1
            fi
            diff -u "$prefix.beam" "$prefix.native"
          done
          report=${standardInputApp.src}/reachability.json
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.functions | has("IO.getn/1") and has("IO.getn/2") and has("IO.getn/3") and
             has("IO.gets/1") and has("IO.gets/2") and has("io.get_line/1") and has("io.get_line/2") and
             has("io.get_chars/2") and has("io.get_chars/3")) and
            (.adapters | has("ExNative.Native.StandardInput.read_line/1") and
             has("ExNative.Native.StandardInput.read_chars/2"))
          ' "$report"
          cp "$report" "$out/reachability.json"
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
            ${malformedInputApp.src}/reachability.json
          cp ${malformedInputApp.src}/reachability.json "$out/malformed.reachability.json"
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
            ${inputBufferBoundaryApp.src}/reachability.json
          cp ${inputBufferBoundaryApp.src}/reachability.json "$out/buffer-boundary.reachability.json"
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.functions | has("IO.read/1") and has("IO.read/2") and has("IO.iodata_empty?/1"))
          ' ${publicReadsApp.src}/reachability.json
          mkdir "$out/public-reads"
          cp ${publicReadsApp.src}/reachability.json "$out/public-reads/reachability.json"
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
            ${actorInputApp.src}/reachability.json
          cp ${actorInputApp.src}/reachability.json "$out/actor.reachability.json"
          report=${processIOInputApp.src}/reachability.json
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.functions | has("IO.gets/1") and has("IO.getn/3") and has("io.get_line/2") and has("io.get_chars/3")) and
            (.adapters | has("exnative_bif.io_input_device/1"))
          ' "$report"
          cp "$report" "$out/process-io-input/reachability.json"
          report=${processIOReadEofApp.src}/reachability.json
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.functions | has("IO.getn/3") and has("IO.read/2") and has("io.get_line/2")) and
            (.adapters | has("List.flatten/1"))
          ' "$report"
          cp "$report" "$out/process-io-read-eof/reachability.json"
        '';
      ioStreamApps = builtins.listToAttrs (map (entry: {
        name = entry;
        value = applicationWith ./tests/stdlib/prerequisites "io_stream"
          "NativeIOStreamContract.${entry}/0" { cargoVendor = bigintVendor; };
      }) [ "constructors" "text" "binary" "suspended" "collect" "error" ]);
      # Build the input files once. Enumerate the same entries on each
      # side without putting an application path into the reference.
      redirectedEvidence = {
        name, apps, fixture, contract, inputs, nullInput ? [],
        processFixture, processContract, processApp, completion ? false
      }: checks:
        let
          each = render: pkgs.lib.concatMapStringsSep "\n" (entry:
            render entry (if builtins.elem entry nullInput then "/dev/null"
              else ''"$out/${entry}.input"'')) (builtins.attrNames apps);
          workers = "1 2 4";
        in compareCorpus name ''
          ${inputs}
          ${each (entry: input: ''
            timeout 120 elixir -r ${fixture} -e "${contract}.${entry}()" < ${input} \
              > "$out/${entry}.beam" 2> "$out/${entry}.beam.stderr"
            test ! -s "$out/${entry}.beam.stderr"
          '')}
          for workers in ${workers}; do
            ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
              -r ${processFixture} -e '${processContract}.main()' \
              > "$out/process-$workers.beam" 2> "$out/process-$workers.beam.stderr"
            ${pkgs.lib.optionalString completion ''
              test "$(tail -n 1 "$out/process-$workers.beam")" = completed
            ''}
            test ! -s "$out/process-$workers.beam.stderr"
          done
        '' ''
          ${each (entry: input: ''
            if ! timeout 120 env -i PATH=/unavailable ${apps.${entry}} < ${input} \
              > "$out/${entry}.native" 2> "$out/${entry}.native.stderr" ||
              [[ -s "$out/${entry}.native.stderr" ]]; then
              cat "$out/${entry}.native.stderr" >&2
              exit 1
            fi
            diff -u "$out/${entry}.beam" "$out/${entry}.native"
            report=${apps.${entry}.src}/reachability.json
            jq -e '.original == {} and .original_macro_expansions == {} and
              .unmeasured_macro_functions == []' "$report"
            mkdir "$out/${entry}"
            cp "$report" "$out/${entry}/reachability.json"
          '')}
          for workers in ${workers}; do
            if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${processApp} \
              > "$out/process-$workers.native" 2> "$out/process-$workers.native.stderr" ||
              [[ -s "$out/process-$workers.native.stderr" ]]; then
              cat "$out/process-$workers.native.stderr" >&2
              exit 1
            fi
            diff -u "$out/process-$workers.beam" "$out/process-$workers.native"
          done
          ${checks}
        '';
      ioStreamEvidence = redirectedEvidence {
        name = "io-stream";
        apps = ioStreamApps;
        fixture = ./tests/stdlib/prerequisites/io_stream.ex;
        contract = "NativeIOStreamContract";
        processFixture = ./tests/stdlib/prerequisites/process_io_stream.ex;
        processContract = "NativeProcessIOStreamContract";
        processApp = processIOStreamApp;
        nullInput = [ "constructors" "collect" ];
        completion = true;
        inputs = ''
          printf 'aé\r\nλx\nfinal' > "$out/text.input"
          printf 'éAa\nZ' > "$out/binary.input"
          printf 'éλx\n' > "$out/suspended.input"
          printf 'λ' > "$out/error.input"
        '';
      } ''
        jq -e '.functions | has("IO.stream/0") and has("IO.stream/1") and has("IO.stream/2") and
          has("IO.binstream/0") and has("IO.binstream/1") and has("IO.binstream/2")' \
          "$out/constructors/reachability.json"
        report=${processIOStreamApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("Enumerable.IO.Stream.reduce/3") and has("Enumerable.IO.Stream.count/1")
            and has("Enumerable.IO.Stream.member?/2") and has("Enumerable.IO.Stream.slice/1")
            and has("Collectable.IO.Stream.into/1") and has("IO.binwrite/2")) and
          (.adapters | has("file.write/2"))
        ' "$report"
        mkdir "$out/process"
        cp "$report" "$out/process/reachability.json"
      '';
      ioOptionsEvidence =
        let
          each = run: ''
            check_options() {
              local entry=$1 workers=$2
              local prefix="$out/$entry-$workers"
              ${run}
            }
            check_options standard 2
            for workers in 1 2 4; do check_options actors "$workers"; done
          '';
        in compareCorpusWith null "io-options" (each ''
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
            -r ${./tests/stdlib/prerequisites/io_options.ex} \
            -e "NativeIOOptionsContract.$entry()" < /dev/null > "$prefix.beam" 2> "$prefix.beam.stderr"
          test ! -s "$prefix.beam.stderr"
        '') ((each ''
          case "$entry" in
            standard) program=${ioOptionsApp} ;;
            actors) program=${actorIOOptionsApp} ;;
          esac
          if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$program" \
            < /dev/null > "$prefix.native" 2> "$prefix.native.stderr" || [[ -s "$prefix.native.stderr" ]]; then
            cat "$prefix.native.stderr" >&2
            exit 1
          fi
          diff -u "$prefix.beam" "$prefix.native"
        '') + ''
          report=${ioOptionsApp.src}/reachability.json
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.functions | has("io.getopts/0") and has("io.getopts/1")) and
            (.adapters | has("exnative_bif.stdio_is_terminal/1"))
          ' "$report"
          cp "$report" "$out/reachability.json"
          report=${actorIOOptionsApp.src}/reachability.json
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.functions | has("io.getopts/0") and has("io.getopts/1")) and
            (.adapters | has("exnative_bif.io_input_device/1") and has("erlang.monitor/2"))
          ' "$report"
          mkdir "$out/actors"
          cp "$report" "$out/actors/reachability.json"
        '');
      binaryInputApps = builtins.listToAttrs (map (entry: {
        name = entry;
        value = applicationWith ./tests/stdlib/prerequisites "binary_input"
          "NativeBinaryInputContract.${entry}/0" { cargoVendor = bigintVendor; };
      }) [ "main" "untranslatable_chunk" "untranslatable_line" ]);
      binaryInputEvidence = redirectedEvidence {
        name = "binary-input";
        apps = binaryInputApps;
        fixture = ./tests/stdlib/prerequisites/binary_input.ex;
        contract = "NativeBinaryInputContract";
        processFixture = ./tests/stdlib/prerequisites/process_binary_input.ex;
        processContract = "NativeProcessBinaryInputContract";
        processApp = processBinaryInputApp;
        inputs = ''
          printf 'éA\r\nñrest\nxøZ' > "$out/main.input"
          printf 'aéB\r\nλxy\nZ' > "$out/untranslatable_chunk.input"
          printf 'within λ\r\nfollowing\n' > "$out/untranslatable_line.input"
        '';
      } ''
        jq -e '
          (.functions | has("IO.binread/1") and has("IO.binread/2") and
           has("file.read/2") and has("file.read_line/1")) and
          (.adapters | has("ExNative.Native.StandardInput.read_binary_chars/2") and
           has("ExNative.Native.StandardInput.read_binary_line/1"))
        ' "$out/main/reachability.json"
        report=${processBinaryInputApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.functions | has("IO.binread/1") and has("IO.binread/2") and
           has("file.read/2") and has("file.read_line/1") and has("ExNative.Native.IoRequest.request/2")) and
          (.adapters | has("exnative_bif.io_input_device/1") and has("erlang.monitor/2"))
        ' "$report"
        mkdir "$out/process"
        cp "$report" "$out/process/reachability.json"
      '';
      registryListenersApp = applicationTargetWith "actor" ./tests/stdlib/native "registry_listeners"
        "NativeRegistryListenersContract.main/0" { actorVendor = actorBigintVendor; };
      registryListenersEvidence = quietScriptEvidence {
        name = "registry-listeners";
        fixture = ./tests/stdlib/native/registry_listeners.ex;
        entry = "NativeRegistryListenersContract.main";
      } ''
        for workers in 1 2 4; do
          if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${registryListenersApp} \
            > "$out/native-$workers.out" 2> "$out/native-$workers.stderr" ||
            [[ -s "$out/native-$workers.stderr" ]]; then
            cat "$out/native-$workers.stderr" >&2
            exit 1
          fi
          diff -u "$out/beam.out" "$out/native-$workers.out"
        done
        report=${registryListenersApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("Registry.start_link/1") and has("Registry.register/3") and
           has("Registry.unregister/2") and has("Registry.unregister_match/3") and has("Process.register/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      registryLockEvidence = stdoutScriptEvidence {
        name = "registry-lock";
        fixture = ./tests/stdlib/native/registry_lock.ex;
        entry = "NativeRegistryLockContract.main";
      } ''
        for workers in 1 2 4; do
          if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${registryLockApp} \
            > "$out/native-$workers.out" 2> "$out/native-$workers.stderr" ||
            [[ -s "$out/native-$workers.stderr" ]]; then
            cat "$out/native-$workers.stderr" >&2
            exit 1
          fi
          diff -u "$out/beam.out" "$out/native-$workers.out"
        done
        report=${registryLockApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("Registry.lock/3") and has("GenServer.reply/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      registryStartupApps = builtins.listToAttrs (map (entry: {
        name = entry;
        value = applicationTargetWith "actor" ./tests/stdlib/native "registry_startup"
          "NativeRegistryStartupContract.${entry}/0" { actorVendor = actorBigintVendor; };
      }) [ "main" "invalid" ]);
      registryStartupEvidence = compareCorpus "registry-startup" ''
        for entry in ${pkgs.lib.escapeShellArgs (builtins.attrNames registryStartupApps)}; do
          prefix="$out/$entry"
          timeout 120 elixir -r ${./tests/stdlib/native/registry_startup.ex} \
            -e "NativeRegistryStartupContract.$entry()" > "$prefix.beam" 2> "$prefix.beam.stderr"
        done
      '' ''
        compare_startup() {
          entry=$1
          program=$2
          prefix="$out/$entry"
          test ! -s "$prefix.beam.stderr"
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS=2 "$program" \
            > "$prefix.native" 2> "$prefix.native.stderr"
          test ! -s "$prefix.native.stderr"
          diff -u "$prefix.beam" "$prefix.native"
        }
        ${pkgs.lib.concatStringsSep "\n" (pkgs.lib.mapAttrsToList (entry: app: ''
          compare_startup ${entry} ${app}
          jq -e '
            .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
            (.adapters | has("Registry.start_link/1"))
          ' ${app.src}/reachability.json
          mkdir "$out/${entry}"
          cp ${app.src}/reachability.json "$out/${entry}/reachability.json"
        '') registryStartupApps)}
        jq -e '.functions | has("Registry.child_spec/1")' "$out/main/reachability.json"
      '';
      registryUniqueEvidence = stdoutScriptEvidence {
        name = "registry-unique";
        fixture = ./tests/stdlib/native/registry_unique.ex;
        entry = "NativeUniqueRegistryContract.main";
      } ''
        run_registry() {
          local workers=$1 application=$2 output=$3 status=0
          timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$application" \
            > "$output.out" 2> "$output.stderr" || status=$?
          if [ "$status" != 0 ] || [ -s "$output.stderr" ]; then
            cat "$output.stderr" >&2
            return 1
          fi
        }
        for workers in 1 2 4; do
          run_registry "$workers" ${registryUniqueApp} "$out/native-$workers"
          diff -u "$out/beam.out" "$out/native-$workers.out"
          run_registry "$workers" ${registryCleanupApp} "$out/shutdown-$workers"
          printf '%s\n' true true true true true | diff -u - "$out/shutdown-$workers.out"
        done
        report=${registryUniqueApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("Registry.start_link/1") and has("Registry.register/3") and
            has("Registry.lookup/2") and has("Registry.unregister/2") and
            has("Registry.keys/2") and has("Registry.values/3") and has("Registry.count/1") and
            has("Registry.match/3") and has("Registry.match/4") and
            has("Registry.count_match/3") and has("Registry.count_match/4") and
            has("Registry.count_select/2") and has("Registry.select/2") and
            has("Registry.unregister_match/3") and has("Registry.unregister_match/4") and
            has("Registry.update_value/3") and
            has("Registry.meta/2") and has("Registry.put_meta/3") and has("Registry.delete_meta/2") and
            has("Registry.dispatch/3") and has("Registry.dispatch/4") and
            has("erlang.phash2/2") and has("ets.insert_new/2") and has("ets.info/2") and
            has("ets.select/2") and has("ets.select_count/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      etsTablesApp = applicationTargetWith "actor" ./tests/stdlib/native "ets_tables"
        "NativeEtsTablesContract.main/0" { actorVendor = actorBigintVendor; ryu = floatShort; };
      etsLookupDefaultApp = applicationTargetWith "actor" ./tests/stdlib/native "ets_lookup_default"
        "NativeEtsLookupDefaultContract.main/0" { actorVendor = actorBigintVendor; };
      etsTablesEvidence = compareReferenceWith {
        copy = reference: ''cp -R --no-preserve=mode ${reference}/. "$out/"'';
      } "ets-tables" ''
        timeout 120 elixir -r ${./tests/stdlib/native/ets_tables.ex} \
          -e 'NativeEtsTablesContract.main()' > "$out/beam.out"
        for workers in 1 2 4; do
          prefix="$out/default-$workers"
          ERL_FLAGS="+S $workers:$workers" timeout 120 elixir \
            -r ${./tests/stdlib/native/ets_lookup_default.ex} -e 'NativeEtsLookupDefaultContract.main()' \
            > "$prefix.beam" 2> "$prefix.beam.stderr"
          test ! -s "$prefix.beam.stderr"
        done
      '' ''
        if ! timeout 120 env -i PATH=/unavailable ${etsTablesApp} \
          > "$out/native.out" 2> "$out/native.stderr" || [[ -s "$out/native.stderr" ]]; then
          cat "$out/native.stderr" >&2
          exit 1
        fi
        diff -u "$out/beam.out" "$out/native.out"
        report=${etsTablesApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("ets.new/2") and has("ets.insert/2") and has("ets.insert_new/2") and has("ets.lookup/2") and
            has("ets.lookup_element/3") and has("ets.member/2") and has("ets.take/2") and
            has("ets.delete/2") and has("ets.delete_object/2") and has("ets.info/2") and
            has("ets.match/2") and has("ets.match_object/2") and has("ets.match_delete/2") and has("ets.select/2") and
            has("ets.select_count/2") and has("ets.select_delete/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
        for workers in 1 2 4; do
          prefix="$out/default-$workers"
          test ! -s "$prefix.beam.stderr"
          if ! timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${etsLookupDefaultApp} \
            > "$prefix.native" 2> "$prefix.native.stderr" || [ -s "$prefix.native.stderr" ]; then
            cat "$prefix.native.stderr" >&2
            exit 1
          fi
          diff -u "$prefix.beam" "$prefix.native"
        done
        report=${etsLookupDefaultApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("ets.lookup_element/4"))
        ' "$report"
        mkdir "$out/default"
        cp "$report" "$out/default/reachability.json"
      '';
      processTimerApp = applicationTargetWith "actor" ./tests/stdlib/native "process_timer"
        "NativeProcessTimerContract.main/0" { actorVendor = actorBigintVendor; };
      processTimerEvidence = pkgs.runCommand "exnative-process-timer-evidence" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir "$out"
        timeout 120 elixir -r ${./tests/stdlib/native/process_timer.ex} \
          -e 'NativeProcessTimerContract.main()' > "$out/beam.out"
        timeout 120 env -i PATH=/unavailable ${processTimerApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        report=${processTimerApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters |
            has("erlang.start_timer/3") and has("erlang.start_timer/4") and
            has("erlang.send_after/3") and has("erlang.send_after/4") and
            has("erlang.read_timer/1") and has("erlang.read_timer/2") and
            has("erlang.cancel_timer/1") and has("erlang.cancel_timer/2"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      processMonitorEvidence = stdoutScriptEvidence {
        name = "process-monitor";
        fixture = ./tests/stdlib/native/process_monitor.ex;
        entry = "NativeProcessMonitorContract.main";
      } ''
        timeout 120 env -i PATH=/unavailable ${processMonitorApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        report=${processMonitorApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.monitor/3"))
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      cliPreference = pkgs.runCommand "exnative-cli-preference-check" {
        nativeBuildInputs = [ independentCompiler ];
        LANG = "C.UTF-8";
      } ''
        bash ${./tests/cli/preference.sh} ${./tests/m0/hello.ex} ${if preference == "safe" then "safe" else "default"}
        touch "$out"
      '';
      # docs/decisions/0014-correctly-rounded-math.md: the pinned Rust port of
      # CORE-MATH matches the pinned CORE-MATH C bit for bit on its worst
      # cases, special values and random inputs in both FMA modes, keeps the
      # upstream notices of every translated file, and builds for every
      # ExNative target. The check is the port's own, built from the pinned
      # revision with this flake's nixpkgs and Rust toolchain.
      coreMathPort = core-math-rs.checks.x86_64-linux.test;
      # docs/decisions/0007-portable-math.md: neither the compiler, the
      # runtime nor a program the compiler emits calls a platform float
      # function. A new forbidden call fails this check naming file and line.
      portableMath = pkgs.runCommand "exnative-portable-math-check" {
        nativeBuildInputs = [ pkgs.gnugrep pkgs.gnused ];
      } ''
        # The generated program's own code. The core_math_rs sources beside
        # it are a dependency, like libm's, held by their own check, which
        # allows mul_add only where the target has the instruction.
        test -d ${mathApplications.musl.src}/core_math_rs
        bash ${./tests/portable-math/check.sh} ${./tests/portable-math/scan.sh} \
          ${./crates/exnative-cli/src} ${mathApplications.musl.src}/src
        touch "$out"
      '';
      # The project-loading check runs in parts, each its own derivation, so
      # that their builds run in parallel: as one script it was each
      # configuration's critical path (docs/plan_context/suite-time.md).
      # projectLoading measures the programs they emit together.
      suiteOrchestration = pkgs.runCommand "exnative-suite-orchestration-check" {
        nativeBuildInputs = [ pkgs.coreutils pkgs.diffutils pkgs.gnused pkgs.jq pkgs.util-linux pkgs.procps ];
      } ''
        bash ${./tests/suite/check.sh} ${./test} ${./.push-checks} ${./tests/suite/fake-nix.sh} \
          ${./nix/build-admission.sh} ${./nix/test-suite.sh}
        timeout 120s bash ${./tests/suite/admission.sh} ${./nix/build-admission.sh}
        bash ${./tests/suite/project-artifacts.sh} ${./tests/project/aggregate.sh} ${./tests/original-code/measure.sh}
        bash ${./tests/suite/independent-build.sh} ${./tests/m0/independent-build.sh}
        bash ${./tests/suite/generated-inputs.sh} ${./nix/generated-inputs.sh}
        touch "$out"
      '';
      mixPortReuseCheck = pkgs.runCommand "exnative-mix-port-reuse-check-helper" {
        nativeBuildInputs = [ pkgs.stdenv.cc ];
      } ''
        mkdir "$out"
        cc -O2 -Wall -Wextra -Werror -fPIC -shared ${./tests/project/diagnostics/reuse-loopback-port.c} \
          -o "$out/reuse.so" -ldl -pthread
      '';
      # Programs under test are compiled from source by the Rust frontend.
      # The oracle scripts also exercise the capture boundary, Mix caching,
      # lock reuse and provenance of a deliberately original macro.
      projectLoadingPart = part:
        let
          frontend = if builtins.elem part [ "simple" "environment" "erlang" "exceptions" ]
            then compiledFrontend else "/no/frontend";
        in pkgs.runCommand "exnative-project-loading-${part}" {
          EXN_MIX_CONTROL = if builtins.elem part [ "erlang" "exceptions" "supervised-otp" ]
            then "${mixCompiler}/bin/exnative" else null;
          EXN_PROJECT_RYU_LIB_DIR = "${floatShort}/lib";
          nativeBuildInputs = tools ++ [ independentCompiler ];
        } ''
          start=$SECONDS
          bash ${./tests/project + "/${part}.sh"} ${cliHelpersFor "project-${part}"}/cli-helpers.sh ${./tests/project} "$out" ${bigintVendor} ${frontend} ${if part == "logger-standard-device" then actorBigintGraphemeVendor else actorBigintVendor}${pkgs.lib.optionalString (part == "exceptions") " ${mixPortReuseCheck}/reuse.so"}
          printf 'project-loading ${part}: %ds wall time\n' "$((SECONDS - start))"
        '';
      # Discover every part, so adding a section cannot omit it from the gate.
      projectLoadingParts = map projectLoadingPart (map (pkgs.lib.removeSuffix ".sh")
        (builtins.filter (name: pkgs.lib.hasSuffix ".sh" name
          && !(builtins.elem name [ "common.sh" "aggregate.sh" ]))
          (builtins.attrNames (builtins.readDir ./tests/project))));
      projectLoading = pkgs.runCommand "exnative-project-loading-check" {
        nativeBuildInputs = [ pkgs.jq ];
      } ''
        bash ${./tests/project/aggregate.sh} "$out" ${./tests/original-code/measure.sh} ${pkgs.lib.concatStringsSep " " projectLoadingParts}
      '';
      erlangTranslation = independentCheck "erlangTranslation";
      # The packaged frontend carries the OTP translations its build stores
      # (nix/translate-otp.exs); without them every run translates these
      # modules again.
      storedOtpTranslations = pkgs.runCommand "exnative-stored-otp-translations-check" { } ''
        for module in erl_parse unicode_util string gen_server supervisor; do
          test -s ${compiledFrontend}/otp/$module.etf
        done
        touch "$out"
      '';
      # The packaged frontend stores ExNative's standard library compiled
      # (nix/compile-stdlib.exs), which its build compiles with Elixir's
      # parser. Every module must load from the store and equal a fresh
      # compile with ExNative's parser (tests/stdlib/stored.exs); a store
      # whose Keyword entry carries List's rewritten BEAM must fail that;
      # and programs must emit the same Rust from the store as from a
      # frontend that compiles the library on each run, built here from the
      # same sources. static_apply's Rust lists the modules a node running it
      # could load, which must not depend on what the frontend compiled. The
      # two frontends are in different directories, which the programs'
      # files must not name: their source maps name the frontend's own
      # files relative to it.
      storedStdlib = pkgs.runCommand "exnative-stored-stdlib-check" {
        nativeBuildInputs = [ mixCompiler elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        export HOME="$TMPDIR"
        EXN_PARSER=${mixCompiler}/bin/exn elixir ${./tests/stdlib/stored.exs} ${compiledFrontend} | tee "$out"
        build() {
          mkdir "$TMPDIR/$1"
          cp -R --no-preserve=mode ${./frontend}/. "$TMPDIR/$1"
          elixir ${./nix/compile-frontend.exs} "$TMPDIR/$1" > /dev/null
        }
        build tampered
        elixir ${./nix/compile-stdlib.exs} "$TMPDIR/tampered"
        elixir ${./tests/stdlib/stored-tamper.exs} "$TMPDIR/tampered"
        if EXN_PARSER=${mixCompiler}/bin/exn elixir ${./tests/stdlib/stored.exs} "$TMPDIR/tampered" > tampered.out 2>&1; then
          echo "a store whose Keyword entry carries List's rewritten BEAM passed" >&2
          exit 1
        fi
        grep -qx 'Keyword: renamed differs from a fresh compile' tampered.out
        build unstored
        emit() {
          mkdir -p "$TMPDIR/emitted-$1"
          EXN_FRONTEND="$2" exn emit-rust "$3" --entry "$4" --target native --out-dir "$TMPDIR/emitted-$1/$5"
        }
        for side in stored:${compiledFrontend} unstored:$TMPDIR/unstored; do
          frontend=''${side#*:} side=''${side%%:*}
          emit "$side" "$frontend" ${./tests/stdlib/native}/option_parser.ex NativeOptionParserContract.main/0 option_parser
          emit "$side" "$frontend" ${./tests/stdlib/native}/enum.ex NativeStdlibEnum.main/0 enum
          emit "$side" "$frontend" ${./tests/m2/values}/collections.ex TypedCollections.main/0 collections
          emit "$side" "$frontend" ${./tests/stdlib/native}/static_apply.ex NativeStaticApplyContract.main/0 static_apply
        done
        diff -r "$TMPDIR/emitted-stored" "$TMPDIR/emitted-unstored"
        echo "option_parser, enum, collections and static_apply emit the same Rust from the store as compiled" >> "$out"
      '';
      stdlibInventory = pkgs.runCommand "exnative-erlang-stdlib-inventory" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        export HOME="$TMPDIR"
        elixir ${./tests/erlang/stdlib_inventory.exs} ${beam.erlang.src} "$out"
      '';
      elixirStdlibInventory = pkgs.runCommand "exnative-elixir-stdlib-inventory" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.gawk ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        mkdir "$out"
        elixir ${./tests/stdlib/prerequisites}/inventory.exs ${elixir}/lib/elixir/lib "$out" > "$out/summary.txt"
        cat "$out/summary.txt"
        test "$(wc -l < "$out/no-abstract-root.tsv")" -eq 1
        awk -F '\t' '
          $1 == "elixir" { core[$3]++; modules[$2] = 1 }
          END {
            exit !(length(modules) == 73 && core["function"] == 1710 &&
              core["macro"] == 123 && core["callback"] == 65 && core["macrocallback"] == 1)
          }
        ' "$out/public-arities.tsv"
        awk -F '\t' '
          $2 == "String" && $4 == "count" && $5 == 2 && $6 == ":binary.matches/2" && $7 == "String.count/2" { matches = 1 }
          $2 == "String" && $4 == "normalize" && $5 == 2 && $6 == ":unicode.characters_to_nfc_binary/1" { normalization = 1 }
          END { exit !(matches && normalization) }
        ' "$out/static-boundaries.tsv"
      '';
      stdlibDifferential = independentCheck "stdlibDifferential";
      # The standard library built natively answers as BEAM does on ordinary
      # input to every function that compiles natively (tests/stdlib/native).
      # The programs that check ExNative's own standard library natively
      # against BEAM (stdlibNative), whose reachability stdlibNativeCoverage
      # reads.
      independentMapPathFixture = pkgs.runCommand "exnative-independent-map-path-source" { } ''
        mkdir "$out"
        # Supply the test macros as source, in the same compilation unit.
        cat ${./frontend/static_map_paths.exs} > "$out/map_path.ex"
        awk '
          NR == 1 {
            print
            print "  import Kernel, except: [put_in: 2, update_in: 2]"
            print "  import ExNative.Frontend.StaticMapPaths"
            next
          }
          { print }
        ' ${./tests/stdlib/native/map_path.ex} >> "$out/map_path.ex"
      '';
      stdlibNativeApplications = let
        withOptions = mode: fixture: entry: options:
          applicationTargetWith mode ./tests/stdlib/native fixture entry
            options;
        native = fixture: entry: cargoVendor:
          withOptions "native" fixture entry { inherit cargoVendor; };
      in {
        base = native "base" "NativeBaseContract.main/0" bigintVendor;
        range = native "range" "NativeRangeContract.main/0" bigintVendor;
        base64 = withOptions "native" "base64" "ErlangBase64Contract.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        arithmetic_reason = withOptions "actor"
          "erlang_arithmetic_reason" "ErlangArithmeticReasonContract.main/0" {
            actorVendor = actorBigintVendor;
          };
        queue = withOptions "native" "queue" "ErlangQueueContract.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        proplists = withOptions "native" "proplists" "ErlangProplistsContract.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        orddict = withOptions "native" "orddict" "ErlangOrddictContract.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        ordsets = withOptions "native" "ordsets" "ErlangOrdsetsContract.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        enum = native "enum" "NativeStdlibEnum.main/0" bigintVendor;
        enum_sum_bounded = native "enum_sum" "EnumSumContract.bounded/0" bigintVendor;
        enum_sum_wide = native "enum_sum" "EnumSumContract.wide/0" bigintVendor;
        enumerable = native "enumerable" "NativeStdlibEnumerable.main/0" bigintVendor;
        stream = native "stream" "NativeStdlibStream.main/0" bigintVendor;
        list = withOptions "native" "list" "NativeStdlibList.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        list_atoms = native "list_atoms" "ListAtomContract.main/0" bigintVendor;
        list_atom_actors = withOptions "actor" "list_atoms" "ListAtomActors.main/0" { actorVendor = actorBigintVendor; };
        list_myers = withOptions "native" "list_myers" "ListMyersContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        list_nested_myers = withOptions "native" "list_nested_myers" "NestedMyersContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        list_tuple_sorter = native "list_tuple_sorter" "ListTupleSorterContract.main/0" bigintVendor;
        lists = native "lists" "NativeStdlibLists.main/0" bigintVendor;
        time = native "time" "NativeStdlibTime.main/0" bigintVendor;
        float_scientific = native "float_scientific" "NativeFloatScientific.main/0" bigintVendor;
        timer = withOptions "native" "timer" "NativeStdlibTimer.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        list_subtract = withOptions "native" "list_subtract" "NativeListSubtract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        map_path = native "map_path" "MapPathContract.main/0" bigintVendor;
        time_actor = withOptions "actor" "time_actor" "NativeStdlibTimeActor.main/0" { actorVendor = actorBigintVendor; };
        keyword = native "keyword" "NativeStdlibKeyword.main/0" bigintVendor;
        integer = native "integer" "NativeStdlibInteger.main/0" bigintVendor;
        enum_consumers = withOptions "native" "enum_consumers" "EnumConsumerContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        enum_finite = withOptions "native" "enum_finite" "EnumFiniteContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        enum_indexing = native "enum_indexing" "EnumIndexingContract.main/0" bigintVendor;
        enum_ordering = withOptions "native" "enum_ordering" "EnumOrderingContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        enum_reductions = native "enum_reductions" "EnumReductionsContract.main/0" bigintVendor;
        enum_extrema = native "enum_extrema" "EnumExtremaContract.main/0" bigintVendor;
        enum_random = withOptions "native" "enum_random" "NativeEnumRandomContract.main/0" { cargoVendor = bigintVendor; inherit mathVendor; ryu = floatShort; coreMath = true; };
        enum_random_actor = withOptions "actor" "enum_random" "NativeEnumRandomContract.actor/0" { actorVendor = actorBigintVendor; inherit mathVendor; ryu = floatShort; coreMath = true; };
        enum_slide = native "enum_slide" "NativeEnumSlideContract.main/0" bigintVendor;
        stream_actor = withOptions "actor" "stream" "StreamResourceTransfers.main/0" { actorVendor = actorBigintVendor; };
        stream_transforms = native "stream_transforms" "StreamTransformsContract.main/0" bigintVendor;
        stream_map = withOptions "native" "stream_map" "StreamMapContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        stream_map_actor = withOptions "actor" "stream_map" "StreamMapContract.main/0" { actorVendor = actorBigintVendor; ryu = floatShort; };
        stream_lists = withOptions "native" "stream_lists" "StreamListsContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        stream_lists_actor = withOptions "actor" "stream_lists" "StreamListsContract.main/0" { actorVendor = actorBigintVendor; ryu = floatShort; };
        stream_joins = withOptions "native" "stream_joins" "StreamJoinsContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        stream_joins_actor = withOptions "actor" "stream_joins" "StreamJoinsContract.main/0" { actorVendor = actorBigintVendor; ryu = floatShort; };
        stream_positions = withOptions "native" "stream_positions" "StreamPositionsContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        stream_positions_actor = withOptions "actor" "stream_positions" "StreamPositionsContract.main/0" { actorVendor = actorBigintVendor; ryu = floatShort; };
        stream_reduce = native "stream_reduce" "StreamReduceContract.main/0" bigintVendor;
        stream_reduce_actor = withOptions "actor" "stream_reduce" "StreamReduceContract.main/0" { actorVendor = actorBigintVendor; };
        stream_sources = native "stream_sources" "StreamSourcesContract.main/0" bigintVendor;
        stream_cycle_timers = native "stream_cycle_timers" "CycleTimersContract.main/0" bigintVendor;
        stream_stateful = withOptions "native" "stream_stateful" "StreamStatefulContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        stream_chunks = withOptions "native" "stream_chunks" "StreamChunkContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        stream_composition = native "stream_composition" "StreamCompositionContract.main/0" bigintVendor;
        stream_distinct = withOptions "native" "stream_distinct" "StreamDistinctContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        stream_transform = native "stream_transform" "StreamTransformOracle.main/0" bigintVendor;
        zip_pair = native "zip_pair" "ZipPairContract.main/0" bigintVendor;
        zip_group = native "zip_group" "NativeZipGroupContract.main/0" bigintVendor;
        map = withOptions "native" "map" "NativeStdlibMap.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        map_set = native "map_set" "NativeMapSetContract.main/0" bigintVendor;
        enum_module_order = withOptions "native" "enum_module_order" "NativeModuleOrderContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        mapset_enumerable = native "mapset_enumerable" "MapSetEnumerableContract.main/0" bigintVendor;
        collection_into = withOptions "native" "collection_into" "NativeIntoContract.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        process = native "process" "NativeStdlibProcess.main/0" bigintVendor;
        term_order = withOptions "native" "term_order" "NativeTermOrder.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        access_paths = native "access_paths" "NativeAccessPaths.main/0" bigintVendor;
        process_actor = withOptions "actor" "process_actor" "NativeStdlibProcessActor.main/0" { actorVendor = actorBigintVendor; };
        version = native "version" "NativeVersionContract.main/0" bigintVendor;
        option_parser = withOptions "native" "option_parser" "NativeOptionParserContract.main/0" {
          cargoVendor = bigintGraphemeVendor;
          pcre2 = regexPcre2.out;
          ryu = floatShort;
        };
        module_info = native "module_info" "NativeModuleInfo.main/0" bigintVendor;
        map_path_independent = applicationWith independentMapPathFixture "map_path" "MapPathContract.main/0" {
          cargoVendor = bigintVendor;
        };
        config = native "config" "NativeStdlibConfig.main/0" bigintVendor;
      };
      independentElixirCheck = name: module: fixture: native: pkgs.runCommand "exnative-independent-${name}-check" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        mkdir -p "$out"
        elixir -r ${./tests/stdlib/native + "/${name}.ex"} -e '${fixture}.main()' > "$out/beam.out" 2> beam.err
        env -i PATH=/unavailable ${native} > "$out/native.out" 2> native.err
        diff -u "$out/beam.out" "$out/native.out"
        coverage=${./tests/stdlib/native}/coverage.exs
        report=${native.src}/reachability.json
        elixir "$coverage" --require-independent ${module} ${fixture} "$report"
        ${pkgs.lib.optionalString (name != "base") ''
          elixir ${./tests/stdlib}/independent_upstream.exs ${vmLibraryTests}/stdlib \
            ${elixir.src}/lib/elixir/test/elixir/${name}_test.exs ${module}
        ''}
        ${pkgs.lib.optionalString (name == "version" || name == "option_parser" || name == "range") ''
          grep '^warning: ' beam.err > beam-warnings.out
          grep '^warning: ' native.err > native-warnings.out
          diff -u beam-warnings.out native-warnings.out
        ''}
        ${pkgs.lib.optionalString (name == "base") ''
          elixir ${./tests/stdlib/base_upstream.exs} ${vmLibraryTests}/stdlib/base.ex \
            ${elixir.src}/lib/elixir/test/elixir/base_test.exs
          jq '.functions["Base.encode16/1"] = [.entry, "Base.decode16/1", "Base.encode16/1"]' "$report" > transitive.json
          if elixir "$coverage" --require-independent Base ${fixture} transitive.json > transitive.out; then exit 1; fi
          grep -Fx 'missing direct native comparison Base.encode16/1' transitive.out
          jq '.original_macro_expansions["Base.encode16/1"]["Kernel.if/2"] = 1' "$report" > original.json
          if elixir "$coverage" --require-independent Base ${fixture} original.json > original.out; then exit 1; fi
          grep -F 'reaches original macro Kernel.if/2' original.out
          jq '.functions["lists.seq/3"] = [.entry, "lists.seq/3"]' "$report" > erlang.json
          if elixir "$coverage" --require-independent Base ${fixture} erlang.json > erlang.out; then exit 1; fi
          grep -F 'executes Erlang library definition lists.seq/3' erlang.out
        ''}
      '';
      stdlibBase = independentElixirCheck "base" "Base" "NativeBaseContract" stdlibNativeApplications.base;
      stdlibMapSet = independentElixirCheck "map_set" "MapSet" "NativeMapSetContract" stdlibNativeApplications.map_set;
      stdlibOptionParser = independentElixirCheck "option_parser" "OptionParser" "NativeOptionParserContract" stdlibNativeApplications.option_parser;
      stdlibRange = independentElixirCheck "range" "Range" "NativeRangeContract" stdlibNativeApplications.range;
      stdlibVersion = independentElixirCheck "version" "Version" "NativeVersionContract" stdlibNativeApplications.version;
      stdlibVersionMixApp = builder {
        cargoVendor = bigintVendor;
        src = independentGeneratedRust "version-project" {
          nativeBuildInputs = [ independentCompiler ];
          LANG = "C.UTF-8";
        } ''
          cp -R ${./tests/stdlib/mix-version} project
          chmod -R u+w project
          exnative emit-rust project --native --entry NativeVersionMix.main/0 --out-dir "$out"
        '';
      };
      binaryBasicsApp = applicationFor ./tests/stdlib/native "binary_basics" "ErlangBinaryBasics.main/0" bigintVendor;
      compiledBinaryPatternEvidence = argumentEvidence {
        name = "compiled-binary-pattern";
        fixture = ./tests/stdlib/prerequisites/compiled_binary_pattern.ex;
        entry = "ErlangCompiledBinaryPatternContract.main";
        cases = [
          { label = "overlap"; args = [ "zabaaba," ]; }
          { label = "missing"; args = [ "aaxa" ]; }
          { label = "empty"; args = [ "" ]; }
          { label = "unicode"; args = [ "éaa" ]; }
        ];
      } (label: args: ''
        env -i PATH=/unavailable ${compiledBinaryPatternApp} ${args} > native.out
        diff -u reference/${label} native.out
        cat native.out >> "$out/output.txt"
      '') ''
        report=${compiledBinaryPatternApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          .adapters["binary.compile_pattern/1"] == [.entry, "binary.compile_pattern/1"]
        ' "$report"
        cp "$report" "$out/reachability.json"
      '';
      binaryStringEvidence = argumentEvidence {
        name = "binary-string";
        fixture = ./tests/stdlib/prerequisites/binary_string.ex;
        entry = "ErlangBinaryStringPrerequisite.beam";
        cases = [
          { label = "default"; args = []; }
          { label = "repeated"; args = [ "aba,,,abababa,," ]; }
          { label = "empty"; args = [ "" ]; }
        ];
      } (label: args: ''
        cp reference/${label} "$out/${label}.beam"
        env -i PATH=/unavailable ${binaryStringApp} ${args} > "$out/${label}.native"
        diff -u "$out/${label}.beam" "$out/${label}.native"
      '') ''
        jq -e '
          .original == {} and .original_macro_expansions == {} and
          .unmeasured_macro_functions == [] and
          .adapters["binary.matches/2"] == [.entry, "binary.matches/2"] and
          .adapters["binary.split/3"] == [.entry, "binary.split/3"]
        ' ${binaryStringApp.src}/reachability.json
        cp ${binaryStringApp.src}/reachability.json "$out/reachability.json"
      '';
      binaryBasicsEvidence = compareCorpus "binary-basics" ''
        elixir -r ${./tests/stdlib/native/binary_basics.ex} -e 'ErlangBinaryBasics.main()' > "$out/beam.out"
        mkdir "$out/erlang-binary-to-list"
        prefix="$out/erlang-binary-to-list/result"
        timeout 120 elixir -r ${./tests/stdlib/prerequisites/erlang_binary_to_list.ex} \
          -e 'NativeErlangBinaryToListContract.main()' > "$prefix.beam" 2> "$prefix.beam.stderr"
      '' ''
        env -i PATH=/unavailable ${binaryBasicsApp} > "$out/native.out"
        diff -u "$out/beam.out" "$out/native.out"
        # This check reads each profile's own reachability report.
        PATH=${pkgs.lib.makeBinPath [ elixir beam.erlang ]}:$PATH \
          elixir ${./tests/erlang/stdlib_module_coverage.exs} ${./tests/stdlib/binary-basics-arities.tsv} \
            binary ErlangBinaryBasics ${binaryBasicsApp.src}/reachability.json > "$out/direct.txt"
        cp ${binaryBasicsApp.src}/reachability.json "$out/reachability.json"
        prefix="$out/erlang-binary-to-list/result"
        test ! -s "$prefix.beam.stderr"
        timeout 120 env -i PATH=/unavailable ${erlangBinaryToListApp} \
          > "$prefix.native" 2> "$prefix.native.stderr"
        test ! -s "$prefix.native.stderr"
        diff -u "$prefix.beam" "$prefix.native"
        report=${erlangBinaryToListApp.src}/reachability.json
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
          (.adapters | has("erlang.binary_to_list/1") and has("erlang.binary_to_list/3"))
        ' "$report"
        cp "$report" "$out/erlang-binary-to-list/reachability.json"
      '';
      stdlibNative = pkgs.runCommand "exnative-stdlib-native-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
      } ''
        test -s ${stdlibBase}/native.out
        test -s ${stdlibMapSet}/native.out
        test -s ${stdlibOptionParser}/native.out
        test -s ${stdlibRange}/native.out
        test -s ${stdlibVersion}/native.out
        set -eu
        # Native frames name ExNative's standard library files as
        # frontend/stdlib/..., never by where the frontend is installed.
        for project in ${pkgs.lib.concatMapStringsSep " " (app: "${app.src}") (builtins.attrValues stdlibNativeApplications)}; do
          if grep -Eo 'file: "/[^"]*frontend/stdlib/[^"]*"' "$project/src/main.rs" | head -n 1 | grep .; then
            echo "$project: a native frame names ExNative's standard library by an absolute path" >&2
            exit 1
          fi
        done
        elixir -r ${./tests/stdlib/mix-version/lib/native_version_mix.ex} -e 'NativeVersionMix.main()' > version-project-beam.out
        env -i PATH=/unavailable ${stdlibVersionMixApp} > version-project-native.out
        diff -u version-project-beam.out version-project-native.out
        jq -e '.original == {} and .original_macro_expansions == {} and
          .unmeasured_macro_functions == [] and (.functions | keys | all(test("^[A-Z]")))' \
          ${stdlibVersionMixApp.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum.ex} -e "NativeStdlibEnum.main()" > enum-beam.out
        ${stdlibNativeApplications.enum} > enum-native.out
        diff -u enum-beam.out enum-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_consumers.ex} -e 'EnumConsumerContract.main()' > enum-consumers-beam.out
        ${stdlibNativeApplications.enum_consumers} > enum-consumers-native.out
        diff -u enum-consumers-beam.out enum-consumers-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_consumers.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_finite.ex} -e 'EnumFiniteContract.main()' > enum-finite-beam.out
        ${stdlibNativeApplications.enum_finite} > enum-finite-native.out
        diff -u enum-finite-beam.out enum-finite-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_finite.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_indexing.ex} -e 'EnumIndexingContract.main()' > enum-indexing-beam.out
        ${stdlibNativeApplications.enum_indexing} > enum-indexing-native.out
        diff -u enum-indexing-beam.out enum-indexing-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_indexing.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_ordering.ex} -e 'EnumOrderingContract.main()' > enum-ordering-beam.out
        ${stdlibNativeApplications.enum_ordering} > enum-ordering-native.out
        diff -u enum-ordering-beam.out enum-ordering-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_ordering.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_reductions.ex} -e 'EnumReductionsContract.main()' > enum-reductions-beam.out
        ${stdlibNativeApplications.enum_reductions} > enum-reductions-native.out
        diff -u enum-reductions-beam.out enum-reductions-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_reductions.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_extrema.ex} -e 'EnumExtremaContract.main()' > enum-extrema-beam.out
        ${stdlibNativeApplications.enum_extrema} > enum-extrema-native.out
        diff -u enum-extrema-beam.out enum-extrema-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_extrema.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_module_order.ex} -e 'NativeModuleOrderContract.main()' > enum-module-order-beam.out
        ${stdlibNativeApplications.enum_module_order} > enum-module-order-native.out
        diff -u enum-module-order-beam.out enum-module-order-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_module_order.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_random.ex} -e 'NativeEnumRandomContract.main()' > enum-random-beam.out
        ${stdlibNativeApplications.enum_random} > enum-random-native.out
        diff -u enum-random-beam.out enum-random-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_random.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_random.ex} -e 'NativeEnumRandomContract.actor()' > enum-random-actor-beam.out
        ${stdlibNativeApplications.enum_random_actor} > enum-random-actor-native.out
        diff -u enum-random-actor-beam.out enum-random-actor-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_random_actor.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_slide.ex} -e 'NativeEnumSlideContract.main()' > enum-slide-beam.out
        ${stdlibNativeApplications.enum_slide} > enum-slide-native.out
        diff -u enum-slide-beam.out enum-slide-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enum_slide.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_sum.ex} -e 'EnumSumContract.bounded()' > enum-sum-bounded-beam.out
        ${stdlibNativeApplications.enum_sum_bounded} > enum-sum-bounded-native.out
        diff -u enum-sum-bounded-beam.out enum-sum-bounded-native.out
        jq -e '.original == {} and (.dependencies | index("ibig")) == null' ${stdlibNativeApplications.enum_sum_bounded.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enum_sum.ex} -e 'EnumSumContract.wide()' > enum-sum-wide-beam.out
        ${stdlibNativeApplications.enum_sum_wide} > enum-sum-wide-native.out
        diff -u enum-sum-wide-beam.out enum-sum-wide-native.out
        jq -e '.original == {} and (.dependencies | index("ibig")) != null' ${stdlibNativeApplications.enum_sum_wide.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/enumerable.ex} -e "NativeStdlibEnumerable.main()" > enumerable-beam.out
        ${stdlibNativeApplications.enumerable} > enumerable-native.out
        diff -u enumerable-beam.out enumerable-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.enumerable.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/mapset_enumerable.ex} -e 'MapSetEnumerableContract.main()' > mapset-enumerable-beam.out
        ${stdlibNativeApplications.mapset_enumerable} > mapset-enumerable-native.out
        diff -u mapset-enumerable-beam.out mapset-enumerable-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.mapset_enumerable.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream.ex} -e "NativeStdlibStream.main()" > stream-beam.out
        ${stdlibNativeApplications.stream} > stream-native.out
        diff -u stream-beam.out stream-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream.ex} -e "StreamResourceTransfers.main()" > stream-actor-beam.out
        ${stdlibNativeApplications.stream_actor} > stream-actor-native.out
        diff -u stream-actor-beam.out stream-actor-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_actor.src}/reachability.json > /dev/null
        for count in -2 2; do
          elixir -r ${./tests/stdlib/native/stream_transforms.ex} -e 'StreamTransformsContract.main()' -- "$count" > "stream-transforms-$count-beam.out"
          ${stdlibNativeApplications.stream_transforms} "$count" > "stream-transforms-$count-native.out"
          diff -u "stream-transforms-$count-beam.out" "stream-transforms-$count-native.out"
        done
        jq -e '.original == {}' ${stdlibNativeApplications.stream_transforms.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_sources.ex} -e 'StreamSourcesContract.main()' > stream-sources-beam.out
        ${stdlibNativeApplications.stream_sources} > stream-sources-native.out
        diff -u stream-sources-beam.out stream-sources-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_sources.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_map.ex} -e 'StreamMapContract.main()' > stream-map-beam.out
        ${stdlibNativeApplications.stream_map} > stream-map-native.out
        diff -u stream-map-beam.out stream-map-native.out
        ${stdlibNativeApplications.stream_map_actor} > stream-map-actor.out
        diff -u stream-map-beam.out stream-map-actor.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_map.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_lists.ex} -e 'StreamListsContract.main()' > stream-lists-beam.out
        ${stdlibNativeApplications.stream_lists} > stream-lists-native.out
        diff -u stream-lists-beam.out stream-lists-native.out
        ${stdlibNativeApplications.stream_lists_actor} > stream-lists-actor.out
        diff -u stream-lists-beam.out stream-lists-actor.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_lists.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_joins.ex} -e 'StreamJoinsContract.main()' > stream-joins-beam.out
        ${stdlibNativeApplications.stream_joins} > stream-joins-native.out
        diff -u stream-joins-beam.out stream-joins-native.out
        ${stdlibNativeApplications.stream_joins_actor} > stream-joins-actor.out
        diff -u stream-joins-beam.out stream-joins-actor.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_joins.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_positions.ex} -e 'StreamPositionsContract.main()' > stream-positions-beam.out
        ${stdlibNativeApplications.stream_positions} > stream-positions-native.out
        diff -u stream-positions-beam.out stream-positions-native.out
        ${stdlibNativeApplications.stream_positions_actor} > stream-positions-actor.out
        diff -u stream-positions-beam.out stream-positions-actor.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_positions.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_reduce.ex} -e 'StreamReduceContract.main()' > stream-reduce-beam.out
        ${stdlibNativeApplications.stream_reduce} > stream-reduce-native.out
        diff -u stream-reduce-beam.out stream-reduce-native.out
        ${stdlibNativeApplications.stream_reduce_actor} > stream-reduce-actor.out
        diff -u stream-reduce-beam.out stream-reduce-actor.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_reduce.src}/reachability.json > /dev/null
        bash ${./tests/stdlib/native/check-alone.sh} ${./tests/stdlib/native/stream_alone.ex} 26 \
          ${independentCompiler}/bin/exn ${mixCompiler}/bin/exn
        mkdir extrema-alone
        (cd extrema-alone && bash ${./tests/stdlib/native/check-alone.sh} \
          ${./tests/stdlib/native/extrema_alone.ex} 17 \
          ${independentCompiler}/bin/exn ${mixCompiler}/bin/exn)
        for entry in alone beside_stream; do
          for target in native actor; do
            status=0
            exn check ${./tests/stdlib/native/own_enumerable.ex} "--$target" --entry "OwnEnumerable.$entry/0" > own-enumerable.log 2>&1 || status=$?
            test "$status" = 1
            grep -F 'error[EXN-UNSUPPORTED]: Enum.reduce/3 takes a function as its enumerable only if Stream made it' own-enumerable.log
          done
        done
        for refused in native.every native.by native.below native.inside native.either \
          actor.every actor.by actor.below actor.inside actor.either actor.frame; do
          status=0
          exn check ${./tests/project/stream-shown.ex} "--''${refused%.*}" --entry "StreamShown.refused_''${refused#*.}/0" > stream-refused.log 2>&1 || status=$?
          test "$status" = 1
          grep -F 'error[EXN-TYPE]: native Kernel.inspect/1 requires a supported value layout' stream-refused.log
        done
        # Regex arguments now travel with the reason. Run all eleven
        # previously refused cases against Elixir in the actor check.
        test -f ${regexActorCheck}
        elixir -r ${./tests/stdlib/native/stream_cycle_timers.ex} -e 'CycleTimersContract.main()' > stream-cycle-timers-beam.out
        ${stdlibNativeApplications.stream_cycle_timers} > stream-cycle-timers-native.out
        diff -u stream-cycle-timers-beam.out stream-cycle-timers-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_cycle_timers.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_stateful.ex} -e 'StreamStatefulContract.main()' > stream-stateful-beam.out
        ${stdlibNativeApplications.stream_stateful} > stream-stateful-native.out
        diff -u stream-stateful-beam.out stream-stateful-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_stateful.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_chunks.ex} -e 'StreamChunkContract.main()' > stream-chunks-beam.out
        ${stdlibNativeApplications.stream_chunks} > stream-chunks-native.out
        diff -u stream-chunks-beam.out stream-chunks-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_chunks.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_composition.ex} -e 'StreamCompositionContract.main()' > stream-composition-beam.out
        ${stdlibNativeApplications.stream_composition} > stream-composition-native.out
        diff -u stream-composition-beam.out stream-composition-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_composition.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_distinct.ex} -e 'StreamDistinctContract.main()' > stream-distinct-beam.out
        ${stdlibNativeApplications.stream_distinct} > stream-distinct-native.out
        diff -u stream-distinct-beam.out stream-distinct-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_distinct.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/stream_transform.ex} -e 'StreamTransformOracle.main()' > stream-transform-beam.out
        ${stdlibNativeApplications.stream_transform} > stream-transform-native.out
        diff -u stream-transform-beam.out stream-transform-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.stream_transform.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/zip_pair.ex} -e 'ZipPairContract.main()' > zip-pair-beam.out
        ${stdlibNativeApplications.zip_pair} > zip-pair-native.out
        diff -u zip-pair-beam.out zip-pair-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.zip_pair.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/zip_group.ex} -e 'NativeZipGroupContract.main()' > zip-group-beam.out
        ${stdlibNativeApplications.zip_group} > zip-group-native.out
        diff -u zip-group-beam.out zip-group-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.zip_group.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/collection_into.ex} -e 'NativeIntoContract.main()' > collection-into-beam.out
        ${stdlibNativeApplications.collection_into} > collection-into-native.out
        diff -u collection-into-beam.out collection-into-native.out
        for entry in invalid_entry invalid_arity invalid_seed; do
          message="map collector requires a key-value pair"
          if [[ $entry == invalid_seed ]]; then
            message="comprehension collector requires an empty list, binary, or typed map"
          fi
          if exnative check ${./tests/stdlib/native/collection_into.ex} --native \
              --entry "NativeIntoContract.$entry/0" --diagnostics json > "collection-$entry.json" 2>&1; then
            echo "accepted invalid map collection in $entry" >&2
            exit 1
          fi
          jq -se --arg message "$message" 'any(.[]; .code == "EXN-TYPE-UNRESOLVED" and
            (.message | contains($message)))' "collection-$entry.json" > /dev/null
        done
        jq -e '.original == {}' ${stdlibNativeApplications.collection_into.src}/reachability.json > /dev/null
        if EXN_ALLOW_MISSING_ELSE=1 exnative check ${./tests/stdlib/native/enumerable.ex} --native --entry NativeStdlibEnumerable.tagged_map/0 --diagnostics json > enumerable-tagged.json 2>&1; then
          echo "a map with an unresolved struct tag was accepted as a plain enumerable map" >&2
          exit 1
        fi
        jq -se 'any(.[]; .code == "EXN-PROTOCOL" and (.message | contains("atom :__struct__ tag")))' enumerable-tagged.json > /dev/null
        elixir -r ${./tests/stdlib/native/list.ex} -e "NativeStdlibList.main()" > list-beam.out
        ${stdlibNativeApplications.list} > list-native.out
        diff -u list-beam.out list-native.out
        mkdir list-atom-beam
        elixirc -o list-atom-beam ${./tests/stdlib/native/list_atoms.ex}
        elixir -pa list-atom-beam -e 'ListAtomContract.main()' > list-atom-beam.out
        ${stdlibNativeApplications.list_atoms} > list-atom-native.out
        diff -u list-atom-beam.out list-atom-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.list_atoms.src}/reachability.json > /dev/null
        elixir -pa list-atom-beam -e 'ListAtomActors.main()' > list-actor-atoms-beam.out
        timeout 120 ${stdlibNativeApplications.list_atom_actors} > list-actor-atoms-native.out
        diff -u list-actor-atoms-beam.out list-actor-atoms-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.list_atom_actors.src}/reachability.json > /dev/null
        bash ${./tests/stdlib/native/list-myers-check.sh} ${./tests/stdlib/native/list_myers.ex} ${stdlibNativeApplications.list_myers}
        jq -e '.original == {}' ${stdlibNativeApplications.list_myers.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/list_nested_myers.ex} -e 'NestedMyersContract.main()' > list-nested-myers-beam.out
        ${stdlibNativeApplications.list_nested_myers} > list-nested-myers-native.out
        diff -u list-nested-myers-beam.out list-nested-myers-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.list_nested_myers.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/list_tuple_sorter.ex} -e 'ListTupleSorterContract.main()' > list-tuple-sorter-beam.out
        ${stdlibNativeApplications.list_tuple_sorter} > list-tuple-sorter-native.out
        diff -u list-tuple-sorter-beam.out list-tuple-sorter-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.list_tuple_sorter.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/lists.ex} -e "NativeStdlibLists.main()" > lists-beam.out
        ${stdlibNativeApplications.lists} > lists-native.out
        diff -u lists-beam.out lists-native.out
        elixir -r ${./tests/stdlib/native/ordsets.ex} -e 'ErlangOrdsetsContract.main()' > ordsets-beam.out
        ${stdlibNativeApplications.ordsets} > ordsets-native.out
        diff -u ordsets-beam.out ordsets-native.out
        jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
          ${stdlibNativeApplications.ordsets.src}/reachability.json >/dev/null
        elixir ${./tests/erlang/stdlib_module_coverage.exs} ${stdlibInventory}/public-functions.tsv \
          ordsets ErlangOrdsetsContract ${stdlibNativeApplications.ordsets.src}/reachability.json
        elixir -r ${./tests/stdlib/native/orddict.ex} -e 'ErlangOrddictContract.main()' > orddict-beam.out
        ${stdlibNativeApplications.orddict} > orddict-native.out
        diff -u orddict-beam.out orddict-native.out
        elixir ${./tests/erlang/stdlib_module_coverage.exs} ${stdlibInventory}/public-functions.tsv \
          orddict ErlangOrddictContract ${stdlibNativeApplications.orddict.src}/reachability.json
        elixir -r ${./tests/stdlib/native/base64.ex} -e 'ErlangBase64Contract.main()' > base64-beam.out
        ${stdlibNativeApplications.base64} > base64-native.out
        diff -u base64-beam.out base64-native.out
        elixir ${./tests/erlang/stdlib_module_coverage.exs} ${stdlibInventory}/public-functions.tsv \
          base64 ErlangBase64Contract ${stdlibNativeApplications.base64.src}/reachability.json
        timeout 120 elixir -r ${./tests/stdlib/native/erlang_arithmetic_reason.ex} \
          -e 'ErlangArithmeticReasonContract.main()' > arithmetic-reason-beam.out 2>/dev/null
        timeout 120 ${stdlibNativeApplications.arithmetic_reason} > arithmetic-reason-native.out 2>/dev/null
        diff -u arithmetic-reason-beam.out arithmetic-reason-native.out
        grep -Fx 'badarith with source frame' arithmetic-reason-native.out >/dev/null
        elixir -r ${./tests/stdlib/native/queue.ex} -e 'ErlangQueueContract.main()' > queue-beam.out
        ${stdlibNativeApplications.queue} > queue-native.out
        diff -u queue-beam.out queue-native.out
        elixir ${./tests/erlang/stdlib_module_coverage.exs} ${stdlibInventory}/public-functions.tsv \
          queue ErlangQueueContract ${stdlibNativeApplications.queue.src}/reachability.json
        elixir ${./tests/stdlib/proplists_order_oracle.exs} ${./tests/stdlib/native/proplists.ex} \
          exnative_order_a exnative_order_b > proplists-beam.out
        elixir ${./tests/stdlib/proplists_order_oracle.exs} ${./tests/stdlib/native/proplists.ex} \
          exnative_order_b exnative_order_a > proplists-beam-reversed.out
        ${stdlibNativeApplications.proplists} > proplists-native.out
        diff -u proplists-beam.out proplists-native.out
        diff -u proplists-beam-reversed.out proplists-native.out
        elixir ${./tests/erlang/stdlib_module_coverage.exs} ${stdlibInventory}/public-functions.tsv \
          proplists ErlangProplistsContract ${stdlibNativeApplications.proplists.src}/reachability.json
        elixir -r ${./tests/stdlib/native/timer.ex} -e "NativeStdlibTimer.main()" > timer-beam.out
        ${stdlibNativeApplications.timer} > timer-native.out
        diff -u timer-beam.out timer-native.out
        elixir -r ${./tests/stdlib/native/process.ex} -e "NativeStdlibProcess.main()" > process-beam.out
        ${stdlibNativeApplications.process} > process-native.out
        diff -u process-beam.out process-native.out
        elixir -r ${./tests/stdlib/native/time.ex} -e "NativeStdlibTime.main()" > time-beam.out
        ${stdlibNativeApplications.time} > time-native.out
        diff -u time-beam.out time-native.out
        elixir -r ${./tests/stdlib/native/time_actor.ex} -e "NativeStdlibTimeActor.main()" > time-actor-beam.out 2>/dev/null
        # The guard turns a monitor that never fires into a failure, not a
        # hung check.
        timeout 120 ${stdlibNativeApplications.time_actor} > time-actor-native.out 2>/dev/null
        diff -u time-actor-beam.out time-actor-native.out
        elixir -r ${./tests/stdlib/native/list_subtract.ex} -e "NativeListSubtract.main()" > subtract-beam.out
        ${stdlibNativeApplications.list_subtract} > subtract-native.out
        diff -u subtract-beam.out subtract-native.out
        elixir -r ${./tests/stdlib/native/term_order.ex} -e "NativeTermOrder.main()" > order-beam.out
        ${stdlibNativeApplications.term_order} > order-native.out
        diff -u order-beam.out order-native.out
        elixir -r ${./tests/stdlib/native/access_paths.ex} -e "NativeAccessPaths.main()" > access-paths-beam.out
        ${stdlibNativeApplications.access_paths} > access-paths-native.out
        diff -u access-paths-beam.out access-paths-native.out
        jq -e '.original == {} and
          ([.original_macro_expansions | keys[] | select(startswith("ExNative.Native.Access") or startswith("ExNative.Native.KernelPaths"))] == []) and
          (.adapters | has("Access.get/2") and has("Access.get_and_update/3") and has("Kernel.get_in/2") and
            has("Kernel.put_in/3") and has("Kernel.update_in/3") and has("Kernel.get_and_update_in/3"))' \
          ${stdlibNativeApplications.access_paths.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/module_info.ex} -e "NativeModuleInfo.main()" > info-beam.out
        ${stdlibNativeApplications.module_info} > info-native.out
        diff -u info-beam.out info-native.out
        elixir -r ${./tests/stdlib/native/float_scientific.ex} -e "NativeFloatScientific.main()" > scientific-beam.out
        ${stdlibNativeApplications.float_scientific} > scientific-native.out
        diff -u scientific-beam.out scientific-native.out
        elixir -r ${./tests/stdlib/native/map.ex} -e "NativeStdlibMap.main()" > map-beam.out
        ${stdlibNativeApplications.map} > map-native.out
        diff -u map-beam.out map-native.out
        jq -e '.original == {}' ${stdlibNativeApplications.map.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/map_path.ex} -e 'MapPathContract.main()' > map-path-beam.out
        ${stdlibNativeApplications.map_path} > map-path-native.out
        diff -u map-path-beam.out map-path-native.out
        jq -e '.original == {} and .capabilities["nested-map-update"] != null' ${stdlibNativeApplications.map_path.src}/reachability.json > /dev/null
        ${stdlibNativeApplications.map_path_independent} > map-path-independent.out
        diff -u map-path-beam.out map-path-independent.out
        jq -e '.capabilities["nested-map-update"] != null' ${stdlibNativeApplications.map_path_independent.src}/reachability.json > /dev/null
        elixir -r ${./tests/stdlib/native/keyword.ex} -e "NativeStdlibKeyword.main()" > keyword-beam.out 2>/dev/null
        ${stdlibNativeApplications.keyword} > keyword-native.out
        diff -u keyword-beam.out keyword-native.out
        jq -e '
          .functions | has("Keyword.merge/2") and has("Keyword.merge/3") and
          has("Keyword.keyword?/1") and (keys | all(startswith("Keyword.copy_keywords") | not))
        ' ${stdlibNativeApplications.keyword.src}/reachability.json
        elixir -r ${./tests/stdlib/native/integer.ex} -e "NativeStdlibInteger.main()" > integer-beam.out 2>/dev/null
        ${stdlibNativeApplications.integer} > integer-native.out
        diff -u integer-beam.out integer-native.out
        elixir -r ${./tests/stdlib/native/process_actor.ex} -e "NativeStdlibProcessActor.main()" > process-actor-beam.out
        timeout 120 ${stdlibNativeApplications.process_actor} > process-actor-native.out
        diff -u process-actor-beam.out process-actor-native.out
        elixir -r ${./tests/stdlib/native/config.ex} -e "NativeStdlibConfig.main()" > config-beam.out
        ${stdlibNativeApplications.config} > config-native.out
        diff -u config-beam.out config-native.out
        # Our Process defines whereis/1, whose adapter needs the actor
        # runtime: a native build must name the target rather than emit Rust
        # that cannot compile.
        cp ${./tests/stdlib/native/whereis_native.ex} whereis_native.ex
        if exnative check whereis_native.ex --native --entry NativeWhereis.main/0 --diagnostics json > whereis.json 2>&1; then
          echo "a native build accepted Process.whereis/1" >&2
          exit 1
        fi
        jq -se 'any(.[]; .code == "EXN-TARGET" and .message == "Process.whereis/1 requires the actor target; build with --actor")' whereis.json > /dev/null
        output_lines=$(cat stream-beam.out stream-actor-beam.out enum-beam.out enumerable-beam.out \
          stream-transforms--2-beam.out stream-transforms-2-beam.out enum-consumers-beam.out \
          stream-sources-beam.out stream-stateful-beam.out enum-finite-beam.out \
          stream-composition-beam.out stream-transform-beam.out enum-ordering-beam.out \
          stream-chunks-beam.out stream-distinct-beam.out enum-indexing-beam.out enum-reductions-beam.out \
          enum-extrema-beam.out enum-random-beam.out enum-slide-beam.out stream-cycle-timers-beam.out zip-group-beam.out \
          enum-module-order-beam.out collection-into-beam.out \
          zip-pair-beam.out list-nested-myers-beam.out map-path-beam.out \
          mapset-enumerable-beam.out list-tuple-sorter-beam.out \
          enum-sum-bounded-beam.out enum-sum-wide-beam.out list-beam.out list-atom-beam.out list-actor-atoms-beam.out \
          lists-beam.out timer-beam.out process-beam.out process-actor-beam.out map-beam.out keyword-beam.out \
          integer-beam.out config-beam.out time-beam.out time-actor-beam.out subtract-beam.out order-beam.out \
          info-beam.out scientific-beam.out | wc -l)
        echo "native Stream, Enum, Enumerable, List, lists, timer, Process, Map, Keyword, Integer, Config, time functions, list subtraction, term order, module info and float formatting agreed with BEAM on $output_lines output lines"
        touch "$out"
      '';
      # Every public function of ExNative's own standard library builds
      # natively in a program that stdlibNative or upstream builds and
      # compares with BEAM, or tests/stdlib/native/pending.exs says why not
      # (tests/stdlib/native/coverage.exs). The BEAM differential runs our
      # source on BEAM, so it cannot show that a function compiles natively.
      collectionApplications = pkgs.lib.getAttrs [
        "collection_into" "enum" "enum_consumers" "enum_extrema" "enum_finite"
        "enum_indexing" "enum_module_order" "enum_ordering" "enum_random" "enum_random_actor"
        "enum_reductions" "enum_slide" "enum_sum_bounded" "enum_sum_wide"
        "enumerable" "list" "list_atom_actors" "list_atoms" "list_myers"
        "list_nested_myers" "list_tuple_sorter" "map" "map_path" "map_path_independent"
        "mapset_enumerable" "stream" "stream_actor" "stream_chunks"
        "stream_composition" "stream_cycle_timers" "stream_distinct"
        "stream_joins" "stream_joins_actor" "stream_lists" "stream_lists_actor" "stream_map" "stream_map_actor" "stream_positions" "stream_positions_actor" "stream_reduce" "stream_reduce_actor" "stream_sources" "stream_stateful" "stream_transform" "stream_transforms"
        "zip_group" "zip_pair"
      ] stdlibNativeApplications // {
        upstream_map = upstreamApplications.map;
        inherit (snippetApplications) streaming_pi streaming_pi_protocol streaming_pi_cli;
      };
      reachabilityReports = applications:
        pkgs.lib.concatMapStringsSep " " (app: "${app.src}/reachability.json") (builtins.attrValues applications);
      # A real stock expansion must fail the provenance check. Keep this
      # reference compiler input out of both native map path programs.
      stockMapPathControl = applicationWithFrontend mixCompiler generatedRust "native" ./tests/stdlib/native "map_path" "MapPathContract.main/0" {
        cargoVendor = bigintVendor;
      };
      stdlibNativeCoverage = pkgs.runCommand "exnative-stdlib-native-coverage-check" {
        passthru.pending = stdlibPendingCheck;
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
        ERL_FLAGS = "+S 2:2";
      } ''
        test -s ${stdlibPendingCheck}
        test -e ${stdlibNative}
        test -e ${upstream}
        test -e ${snippets}
        logger_report=${projectLoadingPart "logger-app-disabled-default"}/programs/actor/reachability.json
        bash ${./tests/stdlib/native/coverage-controls.sh} \
          ${./tests/stdlib/native}/coverage.exs ${vmLibraryTests} ${./tests/stdlib/native/pending.exs} \
          ${stdlibNativeApplications.keyword.src}/reachability.json \
          ${stdlibNativeApplications.stream_cycle_timers.src}/reachability.json \
          "$logger_report" ${processInfoEvidence}/reachability.json \
          ${reachabilityReports stdlibNativeApplications} ${reachabilityReports upstreamApplications} \
          ${binaryBasicsEvidence}/reachability.json ${binaryStringEvidence}/reachability.json \
          ${unicodeNormalizationEvidence}/reachability.json \
          ${processAliasEvidence}/reachability.json ${processMonitorEvidence}/reachability.json \
          ${processTimerEvidence}/reachability.json ${stringUnicodeEvidence}/reachability.json \
          ${filenameEvidence}/reachability.json ${etsTablesEvidence}/reachability.json \
          ${processSpawnEvidence}/reachability.json ${uniqueIntegerEvidence}/reachability.json \
          ${tupleUpdateEvidence}/reachability.json ${staticApplyEvidence}/reachability.json \
          ${stringSplitOptionsEvidence}/reachability.json ${processInfoEvidence}/reachability.json \
          ${processInfoEvidence}/group-leader/reachability.json ${processInfoEvidence}/hibernate/reachability.json "$logger_report"
        bash ${./tests/stdlib/native/collection-provenance-controls.sh} \
          ${./tests/stdlib/native}/coverage.exs \
          ${stockMapPathControl.src}/reachability.json \
          ${stdlibNativeApplications.map.src}/reachability.json \
          ${reachabilityReports collectionApplications}
        touch "$out"
      '';
      stdlibPendingProbe = pkgs.writeShellApplication {
        name = "exnative-stdlib-pending-probe";
        runtimeInputs = [ elixir beam.erlang pkgs.coreutils ];
        text = ''
          scratch=$(mktemp -d -t exnative-stdlib-probe-XXXXXXXX)
          trap 'rm -rf -- "$scratch"' EXIT
          cd "$scratch"
          env -i PATH="$PATH" HOME="$scratch" TMPDIR="$scratch" LANG=C.UTF-8 ERL_FLAGS="+S 2:2" \
            elixir ${./tests/stdlib/native/probe.exs} ${independentCompiler}/bin/exnative \
            ${./tests/stdlib/native/pending.exs} ${./tests/stdlib/native/probe_calls.exs}
        '';
      };
      # A pending entry has a representative source call and a current
      # diagnostic from the ordinary compiler. The probe checks that the
      # two label sets match before testing each call on both targets.
      stdlibPendingCheck = pkgs.runCommand "exnative-stdlib-pending-check" {
        nativeBuildInputs = [ stdlibPendingProbe pkgs.jq ];
      } ''
        exnative-stdlib-pending-probe > "$out"
        jq -e 'type == "object" and all(.[];
          .targets.native.outcome == "rejected" and
          .targets.actor.outcome == "rejected" and
          (.candidate_reason | type) == "string" and
          .candidate_reason == .previous_reason)' "$out" || {
          cat "$out" >&2
          exit 1
        }
      '';
      # The source builder sees only calls, the selection and source files.
      # OTP runs separately, both to check the inputs and to compare results.
      erlangNativeProject = pkgs.runCommand "exnative-erlang-native-project" { } ''
        bash ${./tests/erlang/native-source.sh} ${./tests/erlang/inputs} \
          ${./tests/erlang/native-manifest.txt} ${./tests/erlang/case_funs.ex} \
          ${./tests/erlang/translation_basics.erl} ${./tests/erlang/translation_effects.erl}
      '';
      erlangReferenceInputs = pkgs.lib.fileset.toSource {
        root = ./tests/erlang;
        fileset = pkgs.lib.fileset.unions [
          ./tests/erlang/cases.exs ./tests/erlang/case_funs.ex
          ./tests/erlang/translation_basics.erl ./tests/erlang/translation_effects.erl
        ];
      };
      erlangReferenceProject = pkgs.runCommand "exnative-erlang-reference-project" {
        nativeBuildInputs = [ elixir beam.erlang ];
        LANG = "C.UTF-8";
      } ''
        export HOME="$TMPDIR"
        elixir ${./tests/erlang/native_oracle.exs} ${erlangReferenceInputs} "$out" ${./tests/erlang/native-manifest.txt}
      '';
      erlangNativeApplication = builder {
        src = independentGeneratedRust "erlang-native" {
          nativeBuildInputs = [ independentCompiler pkgs.jq ];
          LANG = "C.UTF-8";
        } ''
          export HOME="$TMPDIR"
          mkdir project
          cp -r --no-preserve=mode,ownership ${erlangNativeProject}/{mix.exs,lib,src} project
          exnative emit-rust project --entry 'NativeOracle.main/0' --target native --out-dir "$out"
          jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' "$out/reachability.json"
        '';
        cargoVendor = bigintVendor;
        ryu = floatShort;
      };
      erlangSurveyCheck = pkgs.runCommand "exnative-erlang-survey-check" {
        nativeBuildInputs = [ pkgs.jq ];
      } ''
        bash ${./tests/erlang/survey-check.sh} ${./tests/erlang/native_survey.sh}
        touch "$out"
      '';
      erlangNative = pkgs.runCommand "exnative-erlang-native-check" {
        nativeBuildInputs = [ elixir beam.erlang ];
        LANG = "C.UTF-8";
      } ''
        test -f ${erlangSurveyCheck}
        test -f ${erlangManifestComparison}
        test -f ${erlangActorComparison}
        for part in mix.exs lib src entries.txt; do
          diff -ru ${erlangReferenceProject}/"$part" ${erlangNativeProject}/"$part"
        done
        bash ${./tests/erlang/native.sh} ${cliHelpersFor "erlang-native"}/cli-helpers.sh ${erlangNativeProject} ${erlangNativeApplication} ${./tests/erlang/native-manifest.txt} ${erlangActorComparison}
        touch "$out"
      '';
      pathExport = pkgs.runCommand "exnative-path-export" {
        nativeBuildInputs = [ pkgs.gnutar ];
      } ''
        mkdir "$out"
        tar --format=ustar --mtime=@0 --owner=0 --group=0 --numeric-owner \
          -C ${labeledCompiler}/bin -cf "$out/exn.tar" exn
        ln -s ${labeledCompiler} "$out/compiler"
      '';
      portableCompiler = compilerFor {
        independent = true;
        rustflags = linuxFrontendFlags pkgs.pkgsMusl regexPcre2;
        triple = target;
        platform = "linux-amd64";
        toolchain = rust;
        portable = true;
      };
      wasiCompiler = compilerFor {
        triple = "wasm32-wasip1";
        platform = "wasm32-wasip1";
        variant = "wasi";
        toolchain = crossRust;
        independent = true;
        rustflags = [ "-Lnative=${(validatorFor wasiRuntime).out}/lib" "-Lnative=${wasiExporter}/lib" ];
        runner = "${pkgs.wasmtime}/bin/wasmtime run -C cache=n -W max-wasm-stack=65536";
        portable = true;
      };
      wasiCompilerBundle = pkgs.runCommand "exnative-wasi-compiler" {
        allowedReferences = [ ];
      } ''
        install -Dm755 ${wasiCompiler}/bin/exn.wasm "$out/bin/exn.wasm"
        mkdir -p "$out/share/exnative"
        install -m644 ${./LICENSE} "$out/share/exnative/LICENSE"
        # exn.wasm holds the parser's code adapted from Elixir's and OTP's
        # sources, whose Apache 2.0 license travels with every copy: the
        # bundle carries the notices the SDKs carry.
        mkdir -p "$out/share/exnative/notices"
        cp -R -- ${applicationNotices} "$out/share/exnative/notices/applications"
        cp -R -- ${compilerNotices} "$out/share/exnative/notices/compiler"
        install -Dm644 ${frontendPcre2.src}/LICENCE.md "$out/share/exnative/notices/pcre2-${frontendPcre2.version}/LICENCE.md"
      '';
      # This build cannot see the VM, recorded frames or the oracle. Its
      # consumer compares the executable's output with pinned Elixir.
      wasiSourceApplication = pkgs.runCommand "exnative-wasi-source-application" {
        nativeBuildInputs = [ independentCompiler crossRust pkgs.wasmtime ];
        allowedReferences = [ ];
        LANG = "C.UTF-8";
      } ''
        for tool in elixir erl mix; do test -z "$(command -v "$tool" || true)"; done
        guest() {
          wasmtime run -C cache=n --dir=. ${wasiCompilerBundle}/bin/exn.wasm "$@"
        }
        cp ${./tests/m1/sdk-macro.ex} macro.ex
        cp ${./tests/m1/sdk-arm64-macro.ex} digest.ex
        guest check digest.ex --native
        cp ${./tests/expander/cases/kernel-regex.ex} regex.ex
        guest check regex.ex --native --entry ExpanderCase.KernelRegex.exported/0
        guest check macro.ex --native
        guest explain-reachability macro.ex --native > guest.json
        exn explain-reachability macro.ex --native > host.json
        diff -u host.json guest.json
        guest emit-rust macro.ex --native --out-dir guest-package
        exn emit-rust macro.ex --native --out-dir host-package
        diff -qr host-package guest-package
        # Two JIT requests yield one diagnostic with both locations.
        # Run the fallback through both the host and the WASI compiler.
        cat >fallback.ex <<'EX'
        defmodule Fallback do
          def main do
            fast = ExNative.Regex.jit!(~r/^(a)$/)
            {:ok, more} = ExNative.Regex.jit(~r/b/)
            IO.inspect(ExNative.Regex.run(fast, "a"))
            IO.inspect(ExNative.Regex.match?(more, "b"))
          end
        end
        EX
        for compiler in guest exn; do
          "$compiler" emit-rust fallback.ex --native --platform wasm32-wasip1 --entry Fallback.main/0 \
            --out-dir "$compiler-fallback" 2> "$compiler.err"
          test "$(grep -cF 'warning[EXN-REGEX-JIT]' "$compiler.err")" = 1
          grep -F 'fallback.ex:3:' "$compiler.err"
          grep -F 'fallback.ex:4:' "$compiler.err"
          grep -F 'wasm32-wasip1' "$compiler.err"
        done
        diff -qr guest-fallback exn-fallback
        RUSTFLAGS="-Lnative=${wasiRuntime}/lib" cargo build --manifest-path guest-fallback/Cargo.toml \
          --frozen --target wasm32-wasip1
        wasmtime run -C cache=n guest-fallback/target/wasm32-wasip1/debug/exnative-application.wasm > actual
        printf '%s\n' '["a", "a"]' 'true' | diff -u - actual
        # Same expression and subject as the native ARM tests, without
        # actor support. Interpreting it must reach the recursion limit.
        cp ${./tests/m1/sdk-jit.ex} depth.ex
        guest emit-rust depth.ex --native --platform wasm32-wasip1 --entry SdkJit.depth/0 \
          --out-dir guest-depth 2> depth.err
        grep -F 'warning[EXN-REGEX-JIT]' depth.err
        RUSTFLAGS="-Lnative=${wasiRuntime}/lib" cargo build --manifest-path guest-depth/Cargo.toml \
          --frozen --target wasm32-wasip1
        printf -v repeated '%032768d' 0
        status=0
        wasmtime run -C cache=n guest-depth/target/wasm32-wasip1/debug/exnative-application.wasm \
          "''${repeated//0/a}" > depth.out 2>&1 || status=$?
        test "$status" = 1
        grep -F 'match_limit_recursion' depth.out
        cargo build --manifest-path guest-package/Cargo.toml --frozen --release --target wasm32-wasip1
        cp guest-package/target/wasm32-wasip1/release/exnative-application.wasm "$out"
      '';
      wasiCompilerProbe = pkgs.runCommand "exnative-wasi-compiler-check" {
        nativeBuildInputs = [ mixCompiler crossRust elixir beam.erlang pkgs.wasmtime ];
        allowedReferences = [ ];
        LANG = "C.UTF-8";
      } ''
        bash ${./tests/m1/wasi-compiler.sh} ${wasiCompilerBundle}/bin/exn.wasm \
          ${./frontend} ${./tests/m1/sdk-macro.ex} \
          ${wasiCompilerBundle}/share/exnative/notices ${applicationNotices} ${compilerNotices} ${wasiSourceApplication}
        touch "$out"
      '';
      macosArm64Target = "aarch64-apple-darwin";
      macosRustFlags = [ "-Clinker=cc" "-Clink-arg=-Wl,-adhoc_codesign" "-Clink-arg=-Wl,-dead_strip_dylibs" ];
      macosRust = darwin.rust-bin.fromRustupToolchain (rustSpec // { targets = [ macosArm64Target ]; });
      macosBeam = darwin.beamMinimal28Packages;
      macosElixir = withMixLockBackport macosBeam.elixir_1_20;
      macosPortableOtp = import ./nix/portable-macos-otp.nix {
        pkgs = darwin;
        elixir = macosElixir;
        erlang = macosBeam.erlang;
      };
      macosPortableRust = import ./nix/sdk-rust-darwin.nix { pkgs = darwin; inherit rustSpec; };
      macosPortableFrontendCheck = import ./nix/macos-sdk-frontend-check.nix {
        pkgs = darwin;
        portableOtp = macosPortableOtp;
        elixirVersion = macosElixir.version;
        erlangVersion = macosBeam.erlang.version;
        stockSentinel = "${macosBeam.erlang}/lib/erlang/erts-16.4.0.7/bin/beam.smp";
      };
      macosArm64Compiler = compilerFor {
        buildPkgs = darwin;
        triple = macosArm64Target;
        platform = "macos-arm64";
        variant = "system";
        toolchain = macosRust;
        independent = true;
        rustflags = macosRustFlags ++ [ "-Lnative=${macosValidator.out}/lib" "-Lnative=${macosExporter}/lib" ];
        portable = true;
      };
      macosCRuntime = import ./nix/c-runtime.nix { pkgs = darwin; erlang = macosBeam.erlang; };
      macosRegex = macosCRuntime.buildRegexPcre2 darwin;
      macosValidator = validatorFor macosRegex;
      macosExporter = import ./nix/prefixed-regex-export.nix {
        pkgs = darwin;
        runtime = macosRegex;
        wrapper = ./crates/exnative-expander/regex-export.c;
      };
      macosSdk = import ./nix/sdk-macos-arm64.nix {
        pkgs = darwin;
        smallSysroot = import ./nix/small-sysroot.nix {
          pkgs = darwin;
          target = macosArm64Target;
          linkerFlags = macosRustFlags;
          rust = macosRust;
          rustWithSources = darwin.rust-bin.fromRustupToolchain (rustSpec // {
            targets = [ macosArm64Target ];
            components = rustSpec.components ++ [ "rust-src" ];
          });
        };
        fastAllocator = darwin.mimalloc.overrideAttrs (old: {
          cmakeFlags = (old.cmakeFlags or [ ]) ++ [ "-DMI_OVERRIDE=OFF" "-DMI_BUILD_SHARED=OFF" "-DMI_BUILD_TESTS=OFF" ];
          doCheck = false;
        });
        inherit compilerNotices;
        compiler = macosArm64Compiler;
        validator = macosValidator;
        rust = macosPortableRust;
        vendor = sdkTlsVendor;
        tls = tlsProvider darwin macosRust macosArm64Target darwin;
        coreMath = coreMathSourceWith darwin;
        pcre2 = macosRegex.out;
        jitPcre2 = ((import ./nix/c-runtime.nix {
          pkgs = darwin;
          erlang = macosBeam.erlang;
          regexJit = true;
        }).buildRegexPcre2 darwin).out;
        ryu = macosCRuntime.buildFloatShort darwin;
        notices = applicationNotices;
        rustflags = macosRustFlags;
      };
      macosSdkCheck = import ./nix/macos-sdk-check.nix {
        callbackProject = applicationFixtures.callbackTraces.project;
        pkgs = darwin;
        sdk = macosSdk;
        inherit compilerNotices;
        cargoChannel = "release: 1.102.0-nightly";
      };
      macosSdkLinkPrograms = import ./nix/macos-sdk-check.nix {
        callbackProject = applicationFixtures.callbackTraces.project;
        pkgs = darwin;
        sdk = macosSdk;
        inherit compilerNotices;
        cargoChannel = "release: 1.102.0-nightly";
        withDevelopmentLinker = true;
      };
      # Only the comparison runs the pinned VM. The preceding build
      # constructs, signs and exercises the native application in isolation.
      macosTlsLoopback = import ./nix/tls-loopback.nix {
        pkgs = darwin;
        rust = macosRust;
        sdk = macosSdk;
        target = macosArm64Target;
        rustflags = macosRustFlags;
      };
      macosSdkLinkCheck = darwin.runCommand "exnative-macos-sdk-link-comparison" {
        nativeBuildInputs = [ darwin.openssl ];
        allowSubstitutes = false;
        allowedReferences = [ ];
        __darwinAllowLocalNetworking = true;
      } ''
        mkdir "$out" home temp
        cp -R --no-preserve=mode ${macosSdkLinkPrograms}/. "$out/"
        (
          mkdir credentials
          cd credentials
          bash ${./tests/tls/certificates.sh}
          /usr/bin/codesign --verify --strict ${macosTlsLoopback}
          ${macosTlsLoopback} > "$out/tls-loopback.txt"
        )
        max_datagram=$(/usr/sbin/sysctl -n net.inet.udp.maxdgram)
        test "$max_datagram" = "$(cat "$out/udp-kernel-limit.txt")"
        cp ${./tests/networking/darwin-udp-limit.ex} udp.ex
        env -i PATH="${macosPortableOtp}/erlang/bin:/usr/bin:/bin" HOME="$PWD/home" \
          TMPDIR="$PWD/temp" LANG=en_US.UTF-8 ERL_FLAGS='+S 2:2' ERL_CRASH_DUMP_SECONDS=0 \
          "${macosPortableOtp}/elixir/bin/elixir" -r udp.ex -e 'NativeDarwinUdpLimit.main()' \
          -- "$((max_datagram + 1))" > "$out/udp.beam.txt"
        diff -u "$out/udp.beam.txt" "$out/udp.native.txt"
      '';
      macosArm64App = import ./nix/macos-arm64-probe.nix {
        pkgs = darwin;
        rust = macosRust;
        compiler = macosArm64Compiler;
        elixir = macosElixir;
        erlang = macosBeam.erlang;
        vendor = sdkVendor;
        coreMath = coreMathSourceWith darwin;
        triple = macosArm64Target;
        rustflags = macosRustFlags;
      };
      macosArm64Dependencies = darwin.runCommand "exnative-macos-arm64-dependency-evidence" {
        nativeBuildInputs = [ darwin.cctools ];
        allowSubstitutes = false;
        allowedReferences = [ ];
      } ''
        mkdir "$out"
        erts=(${macosBeam.erlang}/lib/erlang/erts-*/bin/beam.smp)
        crypto=(${macosBeam.erlang}/lib/erlang/lib/crypto-*/priv/lib/crypto.so)
        ((''${#erts[@]} == 1 && ''${#crypto[@]} == 1))
        report() {
          otool -L "$1" | tail -n +2 |
            sed -E 's@/nix/store/[a-z0-9]+-@<nix>:@g'
        }
        report "''${erts[0]}" >"$out/beam-dylibs.txt"
        report "''${crypto[0]}" >"$out/crypto-dylibs.txt"
        grep -q '<nix>:' "$out/beam-dylibs.txt"
        grep -q '<nix>:openssl' "$out/crypto-dylibs.txt"
        head -1 ${macosElixir}/bin/elixir |
          sed -E 's@/nix/store/[a-z0-9]+-@<nix>:@g' >"$out/elixir-shebang.txt"
      '';
      windowsRegex = cRuntime.buildRegexPcre2 pkgs.pkgsCross.mingw-msvcrt-x86_64;
      windowsExporter = import ./nix/prefixed-regex-export.nix {
        inherit pkgs;
        runtime = windowsRegex;
        wrapper = ./crates/exnative-expander/regex-export.c;
      };
      windowsHostCompiler = { arch, independent }: import ./nix/windows-compiler-host.nix {
        inherit pkgs rustSpec compilerVendor unicodeCaseData otpRelease coreApplications coreOtpHeaders arch independent;
        compilerSources = sourcesFor independent;
        sources = if independent then librarySources else null;
        frontendFlags = pkgs.lib.optionalString independent " -Lnative=${(validatorFor windowsRegex).out}/lib -Lnative=${windowsExporter}/lib";
        revision = if self ? revCount && self ? shortRev
          then "r${toString self.revCount}-${builtins.substring 0 6 self.shortRev}"
          else "revision unavailable";
      };
      windowsAmd64Compiler = windowsHostCompiler { arch = "amd64"; independent = true; };
      windowsArm64Compiler = windowsHostCompiler { arch = "arm64"; independent = false; };
      windowsAmd64Frontend = import ./nix/windows-frontend-fixture.nix {
        inherit pkgs elixir;
        erlang = beam.erlang;
        compiler = windowsHostCompiler { arch = "amd64"; independent = false; };
      };
      windowsAmd64WineCheck = mode: product: pkgs.runCommand "exnative-mswin-amd64-${mode}-wine-check" {
        nativeBuildInputs = [ pkgs.wine64Packages.minimal pkgs.llvmPackages.llvm ];
        allowedReferences = [ ];
        EXN_COMPILER_NOTICES = compilerNotices;
        EXN_PROGRESS_LIMIT = ./tests/progress-limit.sh;
        EXN_CLI_HELPERS = ./tests/cli-helpers.sh;
      } ''
        bash ${./tests/m1/check-windows-host.sh} ${mode} ${product} "$out" ${./tests/m1/windows-host-macro.ex} \
          ${./tests/m1/windows-sdk-app.ex} \
          ${pkgs.lib.optionalString (mode == "sdk-actors" || mode == "frontend") ''
            ${./examples/actor-lifecycle.ex} ${./tests/networking/shared-listener.ex} ${./tests/networking/windows-passive-udp.ex}
          ''}
      '';
      windowsAmd64Rust = import ./nix/sdk-rust-windows.nix { inherit pkgs rustSpec; };
      # Keep Windows OTP and the comparison compiler out of the SDK and
      # its build and run tests. Only this comparison sees both outputs.
      windowsReference = windowsAmd64WineCheck "frontend" windowsAmd64Frontend;
      windowsSdkPrograms = windowsAmd64WineCheck "sdk-actors" windowsAmd64Sdk;
      windowsCompare = name: programs: actors:
        pkgs.runCommand "exnative-mswin-amd64-${name}-comparison" {
          allowedReferences = [ ];
        } ''
          mkdir "$out"
          cp -r --no-preserve=mode ${programs}/. "$out/"
          for file in beam.stdout ${pkgs.lib.optionalString actors "actor.beam.stdout tcp.beam.stdout udp.beam.stdout"}; do
            cp ${windowsReference}/"$file" "$out/$file"
          done
          diff -u "$out/beam.stdout" "$out/app.stdout"
          diff -u "$out/beam.stdout" "$out/run.stdout"
          ${pkgs.lib.optionalString actors ''
            for file in actor.default actor.app actor.run; do
              diff -u "$out/actor.beam.stdout" "$out/$file.stdout"
            done
            for name in tcp udp; do
              diff -u "$out/$name.beam.stdout" "$out/$name.app.stdout"
            done
          ''}
        '';
      windowsSdkComparison = windowsCompare "sdk" windowsSdkPrograms true;
      windowsArm64Rust = import ./nix/sdk-rust-windows.nix {
        inherit pkgs rustSpec;
        arch = "arm64";
      };
      sdkVendor = pkgs.symlinkJoin {
        name = "exnative-sdk-vendor";
        paths = [ bigintVendor networkVendor graphemeVendor mathVendor smallAllocatorVendor ];
      };
      tlsLinks = dynamic:
        let
          triple = if dynamic then "x86_64-unknown-linux-gnu" else target;
          provider = tlsProvider pkgs rust triple (if dynamic then pkgs else pkgs.pkgsMusl);
        in pkgs.writeText "exnative-${triple}-tls-links.toml" (import ./nix/tls-links.nix {
          inherit triple provider;
        });
      sdkTlsVendor = pkgs.symlinkJoin {
        name = "exnative-tls-sdk-vendor";
        paths = [ sdkVendor tlsVendor ];
      };
      tlsProvider = host: toolchain: triple: runtime: import ./nix/tls-provider.nix {
        pkgs = host;
        rust = toolchain;
        target = triple;
        cc = runtime.stdenv.cc;
        vendor = tlsVendor;
        gnu = if triple == "x86_64-unknown-linux-gnu" then sdkGnu
          else if triple == "aarch64-unknown-linux-gnu" then arm64Gnu else null;
      };
      windowsAmd64Sdk = import ./nix/sdk-windows-amd64.nix {
        inherit pkgs compilerNotices elixir;
        compiler = windowsAmd64Compiler;
        pcre2 = windowsRegex;
        validator = validatorFor windowsRegex;
        ryu = cRuntime.buildFloatShort pkgs.pkgsCross.mingw-msvcrt-x86_64;
        rust = windowsAmd64Rust;
        cargo = rust;
        vendor = sdkVendor;
        coreMath = coreMathSource;
        erlang = beam.erlang;
      };
      windowsAmd64GnuSources = import ./nix/sdk-windows-gnu-sources.nix {
        inherit pkgs;
        rust = windowsAmd64Rust;
      };
      windowsAmd64SourceBinutils = import ./nix/windows-source-built-binutils.nix { inherit pkgs; };
      windowsAmd64SourceBinutilsCheck = import ./nix/windows-source-built-binutils-check.nix {
        inherit pkgs compilerNotices;
        sdk = windowsAmd64Sdk;
        binutils = windowsAmd64SourceBinutils;
      };
      sdkGnu = import ./nix/sdk-gnu.nix { inherit pkgs rustSpec; };
      sdkWasi = import ./nix/sdk-wasi.nix {
        inherit pkgs rustSpec;
        pcre2 = wasiPcre2;
        ryu = wasiFloatShort;
      };
      sdkWasiTarget = {
        triple = "wasm32-wasip1";
        rustflags = [ ];
        pcre2 = "wasi/pcre2/lib";
        ryu = "wasi/ryu/lib";
      };
      sdkLayoutContent = {
        version = 1;
        cargo = "rust/bin/cargo";
        rustc = "rust/bin/rustc";
        vendor = "vendor";
        core_math = "core-math";
        native = {
          triple = target;
          rustflags = muslRustFlags;
          pcre2 = "pcre2/lib";
          pcre2_jit = "jit-pcre2/lib";
          ryu = "ryu/lib";
          small_sysroot = "small-sysroot";
          fast_allocator = "fast-allocator/lib/libmimalloc.a";
        };
      };
      sdkLayout = pkgs.writeText "exnative-toolchain.json" (builtins.toJSON sdkLayoutContent);
      # Qualification links to declared Nix development inputs. A release SDK
      # must provide these files on hosts without a Nix store.
      sdkFixture = pkgs.runCommand "exnative-sdk-fixture" { } ''
        sdk="$out/lib/exnative"
        mkdir -p "$out/bin" "$sdk"
        install -m755 ${portableCompiler}/bin/exn "$out/bin/exn"
        install -m644 ${sdkLayout} "$sdk/toolchain.json"
        ln -s ${rust} "$sdk/rust"
        ln -s ${sdkVendor} "$sdk/vendor"
        ln -s ${regexPcre2.out} "$sdk/pcre2"
        ln -s ${(jitRuntime.buildRegexPcre2 pkgs.pkgsMusl).out} "$sdk/jit-pcre2"
        ln -s ${floatShort} "$sdk/ryu"
        ln -s ${smallSysroot} "$sdk/small-sysroot"
        ln -s ${fastAllocator} "$sdk/fast-allocator"
      '';
      portableBuilds = pkgs.runCommand "exnative-offline-application-builds" {
        nativeBuildInputs = [ pkgs.binutils pkgs.jq ];
      } ''
        bash ${./tests/m1/portable.sh} ${cliHelpersFor "portable-builds"}/cli-helpers.sh ${sdkFixture} \
          ${./tests/m1/fixtures/hello.ex} ${./examples/actor-lifecycle.ex} ${./tests/ffi/scalars.ex} ${cFixtures} ${elixir}/bin/elixir
        touch "$out"
      '';
      sdkFullLayoutFor = machine: pkgs.writeText "exnative-toolchain.json" (builtins.toJSON (
        sdkLayoutContent // {
          native = sdkLayoutContent.native // {
            triple = "${machine}-unknown-linux-musl";
            tls = "tls";
          };
          wasi = sdkWasiTarget;
          dynamic = {
            triple = "${machine}-unknown-linux-gnu";
            tls = "dynamic-tls";
            rustflags = [ "-Clinker-flavor=ld.lld" "-Ctarget-feature=-crt-static" ];
            linker = "rust/bin/exn-gnu-linker";
            pcre2 = "dynamic-pcre2/lib";
            pcre2_jit = "dynamic-jit-pcre2/lib";
            ryu = "dynamic-ryu/lib";
          };
        }
      ));
      sdkLinuxAmd64 = import ./nix/sdk-linux.nix {
        validator = frontendPcre2;
        inherit pkgs smallSysroot fastAllocator compilerNotices;
        platform = "linux-amd64";
        triple = target;
        compiler = portableCompiler;
        layout = sdkFullLayoutFor "x86_64";
        rust = import ./nix/sdk-rust.nix { inherit pkgs rustSpec; };
        gnu = sdkGnu;
        wasi = sdkWasi;
        dynamicPcre2 = dynamicRegexPcre2.out;
        dynamicJitPcre2 = (jitRuntime.buildRegexPcre2 pkgs).out;
        jitPcre2 = (jitRuntime.buildRegexPcre2 pkgs.pkgsMusl).out;
        dynamicRyu = dynamicFloatShort;
        vendor = sdkTlsVendor;
        tls = tlsProvider pkgs rust target pkgs.pkgsMusl;
        dynamicTls = tlsProvider pkgs rust "x86_64-unknown-linux-gnu" pkgs;
        coreMath = coreMathSource;
        pcre2 = regexPcre2.out;
        ryu = floatShort;
        notices = applicationNotices;
      };
      sdkArchive = archivePkgs: platform: sdk: archivePkgs.runCommand "exnative-sdk-${platform}-archive" {
        allowedReferences = [ ];
        nativeBuildInputs = [ archivePkgs.gnutar archivePkgs.zstd ];
      } ''
        set -o pipefail
        mkdir "$out"
        tar --format=posix --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
          --pax-option=exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime \
          -C ${sdk} -cf - . |
          zstd -q -T1 -3 -o "$out/exnative-sdk-${platform}.tar.zst"
      '';
      sdkLinuxAmd64Archive = sdkArchive pkgs "linux-amd64" sdkLinuxAmd64;
      sdkHostFixtures = pkgs.runCommand "exnative-sdk-host-fixtures" { allowedReferences = [ ]; } ''
        mkdir "$out"
        cp -r ${./tests/project/simple} "$out/project"
        cp -r ${./tests/tls/startup} "$out/tls-startup"
        install -m644 ${./tests/m1/sdk-macro.ex} "$out/macro.ex"
        install -m644 ${./tests/m1/sdk-jit.ex} "$out/jit.ex"
        install -m644 ${./examples/actor-lifecycle.ex} "$out/actor.ex"
        install -m644 ${./examples/http-loopback.ex} "$out/http.ex"
        install -m644 ${./tests/networking/passive-udp.ex} "$out/udp.ex"
        install -m644 ${./tests/ffi/scalars.ex} "$out/ffi.ex"
        install -m644 ${cFixtures}/libexnative-fixture.a "$out/ffi.a"
        install -m755 ${cFixtures}/oracle "$out/ffi-oracle"
      '';
      sdkLinuxAmd64HostCheck = pkgs.writeShellApplication {
        name = "exnative-sdk-linux-amd64-host-check";
        runtimeInputs = [ pkgs.bubblewrap pkgs.binutils pkgs.diffutils pkgs.findutils pkgs.gnugrep pkgs.wasmtime ];
        text = ''
          export EXN_PROGRESS_LIMIT=${./tests/progress-limit.sh} EXN_CLI_HELPERS=${./tests/cli-helpers.sh}
          exec bash ${./tests/m1/sdk-host.sh} ${sdkLinuxAmd64} ${pkgs.pkgsStatic.busybox}/bin/busybox ${sdkHostFixtures} \
            ${compilerNotices}
        '';
      };
      sdkLinuxAmd64GnuHostCheck = pkgs.writeShellApplication {
        name = "exnative-sdk-linux-amd64-gnu-host-check";
        runtimeInputs = [ pkgs.bubblewrap pkgs.binutils pkgs.coreutils pkgs.diffutils pkgs.gnugrep pkgs.gnused ];
        text = ''
          export EXN_PROGRESS_LIMIT=${./tests/progress-limit.sh} EXN_CLI_HELPERS=${./tests/cli-helpers.sh}
          exec bash ${./tests/m1/sdk-gnu-host.sh} ${sdkLinuxAmd64} \
            ${pkgs.pkgsStatic.busybox}/bin/busybox ${sdkGnu.runtimeRoot} \
            ${./tests/ffi/shared.ex} ${sharedLibraries} ${./tests/tls/startup}
        '';
      };
      crossRust = pkgs.rust-bin.fromRustupToolchain (rustSpec // {
        targets = rustSpec.targets ++ [ "wasm32-wasip1" "aarch64-unknown-linux-musl" ];
      });
      windowsRust = pkgs.rust-bin.fromRustupToolchain (rustSpec // {
        targets = rustSpec.targets ++ [ "x86_64-pc-windows-gnu" "aarch64-pc-windows-gnullvm" ];
      });
      stageCrossSdk = compilerPackage: ''
        test -z "$(command -v nix || true)"
        export HOME="$TMPDIR/home" XDG_CACHE_HOME="$TMPDIR/cache"
        mkdir -p "$HOME" "$XDG_CACHE_HOME" sdk/bin sdk/lib/exnative
        install -m755 ${compilerPackage}/bin/exn sdk/bin/exn
        cp -P -- "${sdkFixture}/lib/exnative/vendor" sdk/lib/exnative/vendor
        ln -s ${crossRust} sdk/lib/exnative/rust
      '';
      arm64Target = "aarch64-unknown-linux-musl";
      arm64Compiler = compilerFor {
        independent = true;
        rustflags = linuxFrontendFlags crossMuslArm64 arm64Pcre2;
        triple = arm64Target;
        platform = "linux-arm64";
        toolchain = crossRust;
        portable = true;
        runner = "${pkgs.qemu-user}/bin/qemu-aarch64";
      };
      crossMuslArm64 = pkgs.pkgsCross.aarch64-multiplatform-musl;
      crossGnuArm64 = pkgs.pkgsCross.aarch64-multiplatform;
      arm64Gnu = import ./nix/sdk-gnu.nix { inherit pkgs rustSpec; arch = "arm64"; };
      arm64Pcre2 = cRuntime.buildRegexPcre2 crossMuslArm64;
      # SLJIT emits a call to GCC's instruction-cache flush on AArch64.
      # The self-contained Rust linker does not have libgcc on its path.
      # Pull the flush and its dependencies from the target runtime.
      arm64JitPcre2 = (jitRuntime.buildRegexPcre2 crossMuslArm64).overrideAttrs (old: {
        postInstall = (old.postInstall or "") + ''
          libgcc=$("$CC" -print-libgcc-file-name)
          "$LD" -r -u __clear_cache -o exnative-clear-cache.o "$libgcc"
          "$NM" --defined-only exnative-clear-cache.o | grep -E ' T __clear_cache$'
          "$AR" rcs "$out/lib/libpcre2-8.a" exnative-clear-cache.o
        '';
      });
      arm64Ryu = cRuntime.buildFloatShort crossMuslArm64;
      arm64FastAllocator = crossMuslArm64.mimalloc.overrideAttrs (old: {
        cmakeFlags = (old.cmakeFlags or [ ]) ++ [ "-DMI_OVERRIDE=OFF" "-DMI_BUILD_SHARED=OFF" "-DMI_BUILD_TESTS=OFF" ];
        doCheck = false;
      });
      arm64SmallSysroot = import ./nix/small-sysroot.nix {
        inherit pkgs;
        rust = crossRust;
        rustWithSources = pkgs.rust-bin.fromRustupToolchain (rustSpec // {
          targets = rustSpec.targets ++ [ arm64Target ];
          components = rustSpec.components ++ [ "rust-src" ];
        });
        target = arm64Target;
      };
      sdkLinuxArm64 = import ./nix/sdk-linux.nix {
        validator = frontendPcre2;
        inherit pkgs compilerNotices;
        platform = "linux-arm64";
        triple = arm64Target;
        smallSysroot = arm64SmallSysroot;
        fastAllocator = arm64FastAllocator;
        compiler = arm64Compiler;
        layout = sdkFullLayoutFor "aarch64";
        wasi = sdkWasi;
        gnu = arm64Gnu;
        tls = tlsProvider pkgs crossRust arm64Target crossMuslArm64;
        dynamicTls = tlsProvider pkgs (pkgs.rust-bin.fromRustupToolchain (rustSpec // {
          targets = [ "aarch64-unknown-linux-gnu" ];
        })) "aarch64-unknown-linux-gnu" crossGnuArm64;
        dynamicPcre2 = (cRuntime.buildRegexPcre2 crossGnuArm64).out;
        dynamicJitPcre2 = (jitRuntime.buildRegexPcre2 crossGnuArm64).out;
        dynamicRyu = cRuntime.buildFloatShort crossGnuArm64;
        rust = import ./nix/sdk-rust.nix {
          inherit pkgs rustSpec;
          hostPackages = crossMuslArm64;
        };
        vendor = sdkTlsVendor;
        coreMath = coreMathSource;
        pcre2 = arm64Pcre2.out;
        jitPcre2 = arm64JitPcre2.out;
        ryu = arm64Ryu;
        notices = import ./nix/application-notices.nix {
          inherit pkgs rust elixir;
          erlang = beam.erlang;
          regexPcre2 = arm64Pcre2;
          jitGcc = crossMuslArm64.stdenv.cc.cc;
          fastAllocator = arm64FastAllocator;
          vendors = [ bigintVendor graphemeVendor mathVendor coreMathVendor smallAllocatorVendor networkVendor tlsVendor ];
          platformLabel = "Linux ARM64";
          includeGlibc = false;
        };
      };
      sdkLinuxArm64Archive = sdkArchive pkgs "linux-arm64" sdkLinuxArm64;
      sdkLinuxArm64Fixtures = pkgs.runCommand "exnative-sdk-arm64-host-fixtures" {
        allowedReferences = [ ];
      } ''
        mkdir "$out"
        install -m644 ${./tests/m1/sdk-arm64-macro.ex} "$out/nif-macro.ex"
        install -m644 ${./tests/m1/sdk-arm64-text.ex} "$out/text.ex"
        install -m644 ${./tests/ffi/shared.ex} "$out/shared.ex"
        cp ${sharedLibrariesFor crossGnuArm64.stdenv}/*.so "$out/"
        cp -r ${arm64Gnu.runtimeRoot}/lib "$out/lib"
        install -m644 ${./tests/m1/sdk-jit.ex} "$out/jit.ex"
        install -m644 ${./tests/m1/sdk-macro.ex} "$out/macro.ex"
        install -m644 ${./examples/actor-lifecycle.ex} "$out/actor.ex"
        install -m644 ${./examples/http-loopback.ex} "$out/http.ex"
      '';
      sdkLinuxArm64HostCheck = pkgs.writeShellApplication {
        name = "exnative-sdk-linux-arm64-host-check";
        runtimeInputs = [ pkgs.bubblewrap pkgs.binutils pkgs.coreutils pkgs.diffutils pkgs.findutils pkgs.gnugrep pkgs.gnused pkgs.wasmtime ];
        text = ''
          export EXN_PROGRESS_LIMIT=${./tests/progress-limit.sh} EXN_CLI_HELPERS=${./tests/cli-helpers.sh}
          export EXN_COMPILER_NOTICES=${compilerNotices}
          exec bash ${./tests/m1/sdk-arm64-host.sh} ${sdkLinuxArm64} \
            ${pkgs.pkgsStatic.qemu-user}/bin/qemu-aarch64 ${pkgs.pkgsStatic.busybox}/bin/busybox ${sdkLinuxArm64Fixtures} "$@"
        '';
      };
      linuxArm64TlsLoopback = import ./nix/tls-loopback.nix {
        inherit pkgs;
        rust = crossRust;
        sdk = sdkLinuxArm64;
        target = arm64Target;
        rustflags = muslRustFlags;
      };
      sdkLinuxArm64Guest = pkgs.runCommand "exnative-sdk-linux-arm64-guest" {
        nativeBuildInputs = [ pkgs.cpio pkgs.gzip ];
        allowedReferences = [ ];
      } ''
        set -euo pipefail
        mkdir "$out"
        cp "${(import nixpkgs { system = "aarch64-linux"; }).linuxPackages.kernel}/Image" "$out/Image"
        mkdir -p root/{bin,dev,fixtures,home,proc,tmp,work}
        cp -a -- ${sdkLinuxArm64} 'root/portable ARM64 SDK'
        install -m755 ${pkgs.pkgsCross.aarch64-multiplatform.pkgsStatic.busybox}/bin/busybox root/bin/busybox
        ${pkgs.pkgsStatic.busybox}/bin/busybox --list | while IFS= read -r tool; do
          test "$tool" = busybox || ln -s busybox "root/bin/$tool"
        done
        install -m755 ${./tests/m1/sdk-arm64-system-init.sh} root/init
        install -m644 ${./tests/m1/sdk-macro.ex} root/fixtures/macro.ex
        install -m644 ${./tests/m1/sdk-jit.ex} root/fixtures/jit.ex
        cp ${./tests/m4}/{cons.ex,cons.expected,cons-sdk.sh} root/fixtures/
        cp -r ${applicationFixtures.callbackTraces.project} root/fixtures/callback-traces
        cp ${./tests/m1/callback-traces-sdk.sh} root/fixtures/callback-traces-sdk.sh
        install -m644 ${./tests/m1/sdk-capabilities.ex} root/fixtures/sdk-capabilities.ex
        cp -r ${./tests/tls/startup} root/fixtures/tls-startup
        install -m755 ${linuxArm64TlsLoopback} root/fixtures/tls-loopback
        cp ${sdkLinuxArm64Fixtures}/{text.ex,shared.ex,*.so} root/fixtures/
        cp -r ${sdkLinuxArm64Fixtures}/lib root/lib
        install -m644 ${./examples/http-loopback.ex} root/fixtures/http.ex
        (cd root; find . -print0 | LC_ALL=C sort -z | cpio --null --create --format=newc --owner=0:0 --quiet | gzip -1) > "$out/guest.cpio.gz"
      '';
      # Share the offline guest. Require HVF on Apple hardware, never TCG
      # fallback. The Linux builder explicitly tests emulated execution.
      linuxArm64SystemCheck = host: accelerator: cpu: host.runCommand "exnative-sdk-linux-arm64-system-check-${accelerator}" {
        outputs = [ "out" "wasm" "capabilities" ];
        nativeBuildInputs = [ host.qemu host.coreutils host.openssl host.cpio host.gzip ];
        allowedReferences = [ ];
        allowSubstitutes = false;
      } ''
        guest=${sdkLinuxArm64Guest}
        # Append fresh test credentials in the sandbox. The guest image and
        # store outputs never contain a private key or an expiring certificate.
        umask 077
        mkdir work
        (cd work && bash ${./tests/tls/certificates.sh})
        cp "$guest/guest.cpio.gz" initrd.gz
        chmod u+w initrd.gz
        printf '%s\n' work/ca.pem work/server.pem work/server.key |
          cpio --create --format=newc --owner=0:0 --quiet | gzip -1 >> initrd.gz
        mkdir "$capabilities"
        receive_file() {
          local file=$1 log=$2
          test "$(grep -Fxc "EXN_BEGIN $file" "$log")" = 1
          test "$(grep -Fxc "EXN_END $file" "$log")" = 1
          sed -n "/^EXN_BEGIN $file$/,/^EXN_END $file$/p" "$log" |
            sed '1d;$d' | base64 -d > "$file"
          sha256sum "$file" | grep -Fxf - "$log"
          mv "$file" "$capabilities/"
        }
        # Each build boots a clean offline filesystem. Keep console noise
        # in the log and publish deterministic results from the guest.
        for check in sdk release dynamic small fast jit-gnu wasi capabilities; do
          echo "Running ARM64 $check with ${accelerator}"
          timeout 1800s qemu-system-aarch64 -no-reboot -nodefaults -machine virt -accel ${accelerator} -cpu ${cpu} -smp 4 -m 4096 \
            -monitor none -serial stdio -display none -nic none -kernel "$guest/Image" -initrd initrd.gz \
            -append "console=ttyAMA0 rdinit=/init panic=1 loglevel=4 EXN_SDK_CHECK=$check" > "$check.log" 2>&1 || {
              sed '/^EXN_WASI_BEGIN/,/^EXN_WASI_END/d' "$check.log" >&2
              echo "ARM64 $check requires the ${accelerator} accelerator" >&2
              exit 1
            }
          tr -d '\r' < "$check.log" > "$check.txt"
          sed '/^EXN_WASI_BEGIN$/,/^EXN_WASI_END$/d; /^EXN_BEGIN /,/^EXN_END /d' "$check.txt"
          if test "$check" = sdk; then
            grep -Fx 'TLS 1.2 and 1.3 verified hostname, ALPN and data' "$check.txt" >> "$out"
            grep -Fx EXN_ARM64_SYSTEM_PROBE_PASSED "$check.txt" >> "$out"
            receive_file jit-graph "$check.txt"
            for profile in debug release; do
              for workers in 1 4; do
                receive_file "callback-traces-$profile-$workers" "$check.txt"
              done
            done
          elif test "$check" = capabilities; then
            test "$(grep -Fxc EXN_CAPABILITIES_LINUX_ARM64 "$check.txt")" = 1
            for file in graph missing present; do
              receive_file "$file" "$check.txt"
            done
            echo linux-arm64 > "$capabilities/platform"
          elif test "$check" = wasi; then
            test "$(grep -cx EXN_WASI_BEGIN "$check.txt")" = 1
            test "$(grep -cx EXN_WASI_END "$check.txt")" = 1
            sed -n '/^EXN_WASI_BEGIN$/,/^EXN_WASI_END$/p' "$check.txt" |
              sed '1d;$d' | base64 -d | gzip -dc > text.wasm
            sha256sum text.wasm | grep -Fxf - "$check.txt"
            if grep -aqF /nix/store/ text.wasm; then exit 1; fi
            cp text.wasm "$wasm"
          elif test "$check" = jit-gnu; then
            grep -Fx EXN_ARM64_GNU_JIT_PASSED "$check.txt" >> "$out"
          else
            grep -Fx "EXN_ARM64_TLS_PASSED $check" "$check.txt" >> "$out"
            if test "$check" = release; then receive_file tls-graph "$check.txt"; fi
          fi
        done
      '';
      sdkLinuxArm64SystemCheck = linuxArm64SystemCheck pkgs "tcg" "max";
      sdkLinuxArm64HardwareCheck = linuxArm64SystemCheck darwin "hvf" "host";
      arm64CompilerProbe = pkgs.runCommand "exnative-linux-arm64-compiler-check" {
        nativeBuildInputs = [ pkgs.binutils pkgs.jq pkgs.qemu-user ];
        LANG = "C.UTF-8";
      } ''
        ${stageCrossSdk arm64Compiler}
        jq '.native |= {triple: "aarch64-unknown-linux-musl", rustflags}' \
          ${sdkFixture}/lib/exnative/toolchain.json > sdk/lib/exnative/toolchain.json
        readelf -h sdk/bin/exn | grep -Eq 'Machine:[[:space:]]+AArch64'
        for tool in elixir mix erl; do test -z "$(command -v "$tool" || true)"; done
        qemu-aarch64 sdk/bin/exn check ${./tests/m1/sdk-arm64-macro.ex} --native
        qemu-aarch64 sdk/bin/exn check ${./tests/m1/sdk-macro.ex} --native
        qemu-aarch64 sdk/bin/exn --about | grep -F 'PF=linux-arm64 VARIANT=musl'
        qemu-aarch64 sdk/bin/exn version --verbose | grep -F 'aarch64-unknown-linux-musl'
        qemu-aarch64 sdk/bin/exn check ${./tests/m1/cross-target.ex} --native
        qemu-aarch64 sdk/bin/exn build ${./tests/m1/cross-target.ex} --native --release --out application-linux-arm64
        qemu-aarch64 application-linux-arm64 --probe > arm64.out
        printf '%s\n' '--probe says café' '239' 'abc' > expected.out
        diff -u expected.out arm64.out
        printf 'The emulated Linux arm64 compiler built a working arm64 executable\n'
        touch "$out"
      '';
      crossApplications = pkgs.runCommand "exnative-cross-application-check" {
        nativeBuildInputs = [ beam.erlang pkgs.binutils pkgs.jq pkgs.qemu-user pkgs.wasmtime pkgs.stdenv.cc ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
        allowedReferences = [ ];
      } ''
        ${stageCrossSdk portableCompiler}
        cp -- ${./tests/m1/cross-target.ex} cross-target.ex
        jq --argjson wasi ${pkgs.lib.escapeShellArg (builtins.toJSON sdkWasiTarget)} \
          '. + {wasi: $wasi}' "${sdkFixture}/lib/exnative/toolchain.json" > sdk/lib/exnative/toolchain.json
        mkdir -p sdk/lib/exnative/wasi
        ln -s ${wasiPcre2} sdk/lib/exnative/wasi/pcre2
        ln -s ${wasiFloatShort} sdk/lib/exnative/wasi/ryu
        sdk/bin/exn check cross-target.ex --native --platform wasm32-wasip1
        sdk/bin/exn build cross-target.ex --native --release --platform wasm32-wasip1
        cp -- ${./tests/m1/wasi-text.ex} wasi-text.ex
        sdk/bin/exn build wasi-text.ex --native --release --platform wasm32-wasip1 --out 'text processing.wasm'
        jq '.native.triple = "aarch64-unknown-linux-musl"' "${sdkFixture}/lib/exnative/toolchain.json" > sdk/lib/exnative/toolchain.json
        sdk/bin/exn build cross-target.ex --native --release --out application-linux-arm64
        test "$(od -An -tx1 -N8 cross-target.wasm)" = ' 00 61 73 6d 01 00 00 00'
        readelf -h application-linux-arm64 | grep -Eq 'Machine:[[:space:]]+AArch64'
        if readelf -l application-linux-arm64 | grep -q INTERP; then
          printf 'Unexpected dynamic interpreter in Linux arm64 fixture\n' >&2
          exit 1
        fi
        ${elixir}/bin/elixir -r cross-target.ex -e 'NativeCrossTarget.main()' -- --probe > beam.out
        printf '%s\n' '--probe says café' '239' 'abc' > expected.out
        diff -u expected.out beam.out
        wasmtime run cross-target.wasm --probe > wasm.out
        diff -u expected.out wasm.out
        ${elixir}/bin/elixir -r wasi-text.ex -e 'WasiText.main()' -- café🍊 > text-beam.out
        wasmtime run 'text processing.wasm' café🍊 > text-wasm.out
        diff -u text-beam.out text-wasm.out
        qemu-aarch64 application-linux-arm64 --probe > arm64.out
        diff -u expected.out arm64.out
        printf 'WASI and Linux arm64 applications matched pinned Elixir stdout and CLI arguments\n'
        mkdir -p "$out"
        cp -- cross-target.wasm "$out/application.wasm"
        cp -- application-linux-arm64 'text processing.wasm' "$out/"
      '';
      fixtures = ./tests/m1/fixtures;
      # Build compiler-produced application sources via the same function that
      # the public build command invokes. Nix builds this graph without nesting.
      applicationFor = fixtureRoot: fixture: entry: cargoVendor:
        applicationWith fixtureRoot fixture entry { inherit cargoVendor; };
      applicationWith = applicationTargetWith "native";
      # All ordinary fixture roots go through the same Rust compiler. Only
      # the stock map expansion control uses the reference entry point.
      applicationTargetWith = applicationWithFrontend independentCompiler independentGeneratedRust;
      applicationWithFrontend = frontendCompiler: generate: mode: fixtureRoot: fixture: entry: dependencies:
        assert pkgs.lib.assertMsg
          (builtins.isPath fixtureRoot || builtins.elem fixtureRoot (builtins.attrValues parserCorpusGenerated))
          "applicationTargetWith: the fixture root of ${fixture} is generated by the build but is not in parserCorpusGenerated, the generated roots of the parser corpus";
        let
          # Keep test drivers out of generated program inputs. The original
          # fixture path still goes through the corpus assertion above.
          sources = if fixtureRoot == patternFixtures then patternSources else fixtureRoot;
          source = "${sources}/${fixture}.ex";
          relativeSource = dependencies.relativeSource or false;
          absoluteLocalSource = dependencies.absoluteLocalSource or false;
          # A program that calls a transcendental :math function builds the
          # core_math_rs sources; only such fixtures name them (coreMath =
          # true), or name other sources in their place (coreMath = a path).
          coreMath = dependencies.coreMath or false;
          # contentAddressed = true makes the generated Rust a floating
          # content-addressed output, so that a compiler change which emits
          # the same Rust reuses the program's cargo build (early cutoff).
          # Off, the derivation carries no __contentAddressed at all: even a
          # false one makes Nix require the ca-derivations feature.
          contentAddressed = dependencies.contentAddressed or contentAddressedPrograms;
          coreMathPath = if builtins.isBool coreMath
            then (if coreMath then coreMathSource else null)
            else coreMath;
          sourceArgument = if absoluteLocalSource then ''"$PWD/${fixture}.ex"''
            else if relativeSource then "${fixture}.ex" else source;
        in builder (builtins.removeAttrs dependencies [ "relativeSource" "absoluteLocalSource" "coreMath" "contentAddressed" ] // {
          src = generate fixture ({
            nativeBuildInputs = [ frontendCompiler ];
            EXN_CORE_MATH_SOURCE = coreMathPath;
            # Differential fixtures exercise Elixir's implicit returns and
            # CaseClauseError. The runnable examples use the shipping default.
            EXN_ALLOW_MISSING_ELSE = if fixtureRoot == ./examples then null else "1";
            ERL_FLAGS = "+S 2:2";
            LANG = "C.UTF-8";
          } // pkgs.lib.optionalAttrs contentAddressed {
            __contentAddressed = true;
            outputHashMode = "recursive";
            outputHashAlgo = "sha256";
          }) ''
            ${pkgs.lib.optionalString (relativeSource || absoluteLocalSource) "cp -- ${source} ${fixture}.ex\n"}exnative emit-rust ${sourceArgument} --entry '${entry}' --target ${mode} --out-dir "$out"
          '';
        });
      application = fixture: entry: applicationFor fixtures fixture entry null;
      # The pilot of early cutoff (docs/plan_context/suite-time.md): hello
      # built from content-addressed generated Rust, and the m1 check's test
      # of it. Not every builder's daemon has the ca-derivations feature,
      # and an evaluator needs it too, so nothing builds this by default:
      #   nix build --extra-experimental-features ca-derivations \
      #     .#legacyPackages.x86_64-linux.caPilot.check
      caPilot = rec {
        hello = applicationWith fixtures "hello" "Hello.main/0" { cargoVendor = null; contentAddressed = true; };
        check = pkgs.runCommand "exnative-ca-pilot-check" { } ''
          test "$(${hello})" = 'hello world'
          touch "$out"
        '';
      };
      applications = {
        hello = application "hello" "Hello.main/0";
        pruned = application "pruned" "Hello.main/0";
        puts = application "puts" "PutCases.main/0";
        calls = application "calls" "Calls.main/0";
        defaults = application "defaults" "Defaults.main/0";
        sigil = application "sigil" "NativeSigil.main/0";
      };
      applicationPaths = name: apps: pkgs.writeText "exnative-${name}-applications.json" (builtins.toJSON (builtins.mapAttrs
        (_: app: { executable = "${app}"; evidence = "${app.evidence}"; })
        apps));
      # The frontend parses with the compiler's parser (frontend/parser.exs).
      frontendParser = pkgs.runCommand "exnative-frontend-parser-check" {
        nativeBuildInputs = [ mixCompiler elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        export HOME="$TMPDIR"
        bash ${./tests/parser/frontend-parse.sh} ${mixCompiler}/bin/exn ${./frontend} \
          ${./tests/progress-limit.sh} ${./tests/cli-helpers.sh} ${./examples} | tee "$out"
      '';
      # The frontend's project scheduler (frontend/parallel_compiler.exs)
      # against Elixir's (tests/scheduler/oracle.sh): every Mix
      # project among the test fixtures, found by their mix.exs files, and
      # the scheduler's own fixtures, compiled from clean twice by Elixir's
      # scheduler and once by ours (after a first build whose atoms each then
      # creates first), to beams that agree wherever Elixir's two builds agree
      # and the same diagnostics. environment-lifecycle is an overlay of appenv,
      # assembled here as its check assembles it. The Phoenix acceptance
      # application comes with its fetched dependencies, which Mix compiles
      # with it, in the same VM and through the same scheduler: about 40
      # projects that wait on each other's modules. Hex provides their SCM,
      # and rebar3 builds the Erlang ones. The oracle and its own fixtures
      # live apart from tests/project, which every project-loading part takes
      # whole, so that editing them reruns this check alone.
      # Retain each complete Mix project including path dependencies and
      # the appenv directory used to assemble environment-lifecycle. A
      # standalone program or shell harness cannot affect these builds.
      mixProjectFixtures =
        let
          root = ./tests/project;
          entries = builtins.readDir root;
          isProject = name: entries.${name} == "directory"
            && builtins.hasAttr "mix.exs" (builtins.readDir (root + "/${name}"));
          projects = builtins.filter isProject (builtins.attrNames entries);
        in pkgs.lib.fileset.toSource {
          inherit root;
          fileset = pkgs.lib.fileset.unions (map (name: root + "/${name}") projects);
        };
      # The fixture Mix projects projectScheduler checks and the expander's
      # oracle records, in the Bash array "projects": every project under
      # tests/project and tests/stdlib, with environment-lifecycle assembled
      # over appenv in $TMPDIR as its check assembles it, and the scheduler's
      # own fixtures under tests/scheduler.
      schedulerProjects = ''
        projects=()
        while IFS= read -r project; do
          if test "''${project##*/}" = environment-lifecycle; then
            cp -r --no-preserve=mode,ownership "$project/../appenv" "$TMPDIR/environment-lifecycle"
            cp "$project/env_lifecycle.ex" "$TMPDIR/environment-lifecycle/lib/"
            cp "$project/runtime.exs" "$TMPDIR/environment-lifecycle/config/"
            cp "$project/mix.exs" "$TMPDIR/environment-lifecycle/"
            project=$TMPDIR/environment-lifecycle
          fi
          projects+=("$project")
        done < <(find ${mixProjectFixtures} ${./tests/stdlib} -mindepth 2 -maxdepth 2 -name mix.exs -printf '%h\n' | LC_ALL=C sort
          find ${./tests/scheduler} -mindepth 2 -maxdepth 2 -name mix.exs -printf '%h\n' | LC_ALL=C sort)
      '';
      # The Phoenix acceptance application, assembled in $TMPDIR with its
      # fetched dependencies and appended to "projects". Building it needs
      # Hex, rebar3, HEX_OFFLINE and MIX_REBAR3, as projectScheduler and the
      # expander's oracle set them.
      schedulerPhoenix = ''
        mkdir "$TMPDIR/phoenix"
        cp -r --no-preserve=mode,ownership ${phoenixAcceptance.source}/. "$TMPDIR/phoenix/"
        cp -r --no-preserve=mode,ownership ${phoenixAcceptance.dependencies} "$TMPDIR/phoenix/deps"
        projects+=("$TMPDIR/phoenix")
      '';
      projectScheduler = pkgs.runCommand "exnative-project-scheduler-check" {
        nativeBuildInputs = [ mixCompiler elixir beam.erlang phoenixAcceptance.hex beam.rebar3 ];
        LANG = "C.UTF-8";
        HEX_OFFLINE = "1";
        MIX_REBAR3 = "${beam.rebar3}/bin/rebar3";
      } ''
        export HOME="$TMPDIR"
        ${schedulerProjects}
        ${schedulerPhoenix}
        # The oracle runs from the copy of tests/scheduler, so that it finds
        # compile.exs, atoms.exs, compare.exs and macro_evidence.exs beside it.
        bash ${./tests/scheduler}/oracle.sh ${mixCompiler}/bin/exn ${./frontend} \
          ${./tests/progress-limit.sh} ${./tests/cli-helpers.sh} "''${projects[@]}" | tee "$out"
        test "''${PIPESTATUS[0]}" = 0
      '';
      # Reuse each target's generated Rust across the four Cargo builds.
      raiseProfiles =
        let
          pair = name: flags:
            let
              native = applicationWith ./tests/m1 "raise-profiles" "NativeRaiseProfiles.fail/0" flags;
              actor = applicationTargetWith "actor" ./tests/m1 "raise-profiles" "NativeRaiseProfiles.actor/0"
                (flags // { inherit actorVendor; });
            in "${name} ${native} ${actor}";
        in pkgs.lib.concatStringsSep " " [
          (pair "debug" { release = false; })
          (pair "release" { })
          (pair "fast" { inherit fastAllocator; })
          (pair "small" { inherit smallSysroot; })
        ];
      raiseProfilesCheck = pkgs.runCommand "exnative-raise-profiles" {} ''
        bash ${./tests/m1/raise-profiles.sh} ${./README.md} ${raiseProfiles}
        touch "$out"
      '';
      # Preserve the pinned compiler's default-argument provenance as a
      # reference. No generated application reads this file.
      defaultArgumentReference = pkgs.runCommand "exnative-default-argument-reference" {
        nativeBuildInputs = [ mixCompiler elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        exnative explain-reachability ${fixtures}/defaults.ex --entry Defaults.main/0 --target native > "$out"
      '';
      m1 = pkgs.runCommand "exnative-m1-check" {
        nativeBuildInputs = [ standaloneCompiler elixir beam.erlang pkgs.jq pkgs.binutils ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
        # A compiler that prefers the safe side enables the alternate features.
        EXN_EXPECTED_FEATURES = if preference == "safe" then ''["default","safe-list-cell"]'' else "[]";
      } ''
        # Only the watchdog control holds an external compiler child.
        # Normal source commands below use the standalone compiler.
        PATH="${mixCompiler}/bin:$PATH" timeout --kill-after=5s 10m bash ${./tests/m1/deadline.sh} ${cliHelpersFor "deadline"}/cli-helpers.sh ${./tests/m0/hello.ex} \
          ${./tests/progress-limit.sh}
        test -f ${raiseProfilesCheck}
        bash ${./tests/m1/count-work.sh} ${cliHelpersFor "count-work"}/cli-helpers.sh
        bash ${./tests/m1/work-budgets.sh} ${cliHelpersFor "work-budgets"}/cli-helpers.sh
        elixir ${./tests/m1/frontend-work.exs} ${./frontend}/work.exs
        bash ${./tests/m1/check.sh} ${cliHelpersFor "m1"}/cli-helpers.sh ${fixtures} ${applicationPaths "m1" applications} ${m0} ${./frontend} "$out" ${defaultArgumentReference}
      '';
      numericFixtures = ./tests/m2/fixtures;
      numericApplications = {
        bitwise = applicationFor numericFixtures "bitwise" "BoundedBitwise.main/0" null;
        bitwise-big = applicationFor numericFixtures "bitwise-big" "BigBitwise.main/0" bigintVendor;
        bounded = applicationFor numericFixtures "bounded" "BoundedIntegers.main/0" null;
        comparison = applicationFor numericFixtures "comparison" "ScalarComparisons.main/0" null;
        float = applicationFor numericFixtures "float" "FloatArithmetic.main/0" null;
        float-big = applicationFor numericFixtures "float-big" "FloatBigArithmetic.main/0" bigintVendor;
        float-overflow = applicationFor numericFixtures "float-overflow" "FloatOverflow.main/0" null;
        float-zero = applicationFor numericFixtures "float-zero" "FloatZeroDivisor.main/0" null;
        promotion = applicationFor numericFixtures "promotion" "PromotedIntegers.main/0" bigintVendor;
        radix = applicationFor numericFixtures "radix" "RadixConversions.main/0" null;
        radix-base = applicationFor numericFixtures "radix-base" "RadixInvalidBase.main/0" null;
        radix-big = applicationFor numericFixtures "radix-big" "RadixBigConversions.main/0" bigintVendor;
        radix-invalid = applicationFor numericFixtures "radix-invalid" "RadixInvalidText.main/0" bigintVendor;
        zero = applicationFor numericFixtures "zero" "ZeroDivisor.main/0" null;
        zero-big = applicationFor numericFixtures "zero-big" "BigZeroDivisor.main/0" bigintVendor;
      };
      m2Numeric = pkgs.runCommand "exnative-m2-numeric-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
        LANG = "C.UTF-8";
      } ''
        bash ${./tests/m2/numeric.sh} ${cliHelpersFor "numeric"}/cli-helpers.sh ${numericFixtures} ${applicationPaths "m2-numeric" numericApplications}
        touch "$out"
      '';
      valueFixtures = ./tests/m2/values;
      independentValue = fixture: entry: cargoVendor:
        applicationWith valueFixtures fixture entry { inherit cargoVendor; };
      independentValues = {
        collections = independentValue "collections" "TypedCollections.main/0" null;
        contracts = independentValue "contracts" "ContractValues.main/0" null;
        module-contracts = independentValue "contracts" "ContractValues.module_main/0" null;
        sign-contracts = independentValue "contracts" "ContractValues.signed_main/0" bigintVendor;
        unchecked-sign = independentValue "contracts" "ContractValues.unchecked_sign/0" bigintVendor;
        no-return = independentValue "no-return" "NoReturnContracts.main/0" bigintVendor;
        equality = independentValue "equality" "StructuralEquality.main/0" null;
        equality-pairs = independentValue "equality" "StructuralEquality.every_pair/0" null;
        maps = independentValue "maps" "TypedMaps.main/0" null;
        map-update = independentValue "maps" "TypedMaps.missing/0" null;
        empty-map-update = independentValue "maps" "TypedMaps.empty_update/0" null;
        map-sizes = independentValue "map-sizes" "NativeMapSizes.main/0" bigintVendor;
        sequence = independentValue "sequence" "NativeListSequence.main/0" bigintVendor;
        structs = independentValue "structs" "NativeStructs.main/0" null;
        map-aliasing = independentValue "map-aliasing" "NativeMapAliasing.main/0" bigintVendor;
        map-determinism-small = independentValue "map-determinism" "NativeMapDeterminism.small/0" bigintVendor;
        map-determinism-large = independentValue "map-determinism" "NativeMapDeterminism.large/0" bigintVendor;
        map-determinism-control = independentValue "map-determinism" "NativeMapDeterminism.control/0" bigintVendor;
        list-ops = independentValue "list-ops" "NativeListOps.main/0" bigintVendor;
        deep-maps = independentValue "deep-maps" "NativeDeepMaps.main/0" bigintVendor;
        deep-maps-inner = independentValue "deep-maps" "NativeDeepMaps.missing_inner/0" bigintVendor;
        deep-maps-update = independentValue "deep-maps" "NativeDeepMaps.missing_update/0" bigintVendor;
        deep-maps-fetch = independentValue "deep-maps" "NativeDeepMaps.missing_fetch/0" bigintVendor;
      };
      m2Values = pkgs.runCommand "exnative-m2-values-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${./tests/m2/values.sh} ${cliHelpersFor "values"}/cli-helpers.sh ${valueFixtures} ${applicationPaths "m2-values" independentValues}
        touch "$out"
      '';
      mathFixtures = ./tests/m2/math;
      mathApplications = {
        musl = applicationWith mathFixtures "fixture" "NativeMathFixture.main/0" {
          cargoVendor = bigintVendor;
          inherit mathVendor;
          coreMath = true;
        };
        glibc = applicationWith mathFixtures "fixture" "NativeMathFixture.main/0" {
          dynamic = true;
          cargoVendor = bigintVendor;
          inherit mathVendor;
          coreMath = true;
        };
        constants = applicationFor mathFixtures "fixture" "NativeMathFixture.constants/0" null;
        # The fixture with the port whose atan2 table is bypassed, for the
        # input that reaches RoundingUnproven there.
        unproven = applicationWith mathFixtures "fixture" "NativeMathFixture.main/0" {
          cargoVendor = bigintVendor;
          inherit mathVendor;
          coreMath = coreMathUnproven;
        };
        # The size budgets: programs that differ only in the functions they
        # call. The libm-only one names no core_math_rs sources, so it
        # cannot build if it needed them.
        size_floor = applicationWith mathFixtures "size" "NativeMathSize.floor_only/0" {
          cargoVendor = bigintVendor;
          inherit mathVendor;
        };
        size_exp = applicationWith mathFixtures "size" "NativeMathSize.exp_only/0" {
          cargoVendor = bigintVendor;
          inherit mathVendor;
          coreMath = true;
        };
        size_all = applicationWith mathFixtures "size" "NativeMathSize.all_twenty/0" {
          cargoVendor = bigintVendor;
          inherit mathVendor;
          coreMath = true;
        };
      };
      m2Math = pkgs.runCommand "exnative-m2-math-check" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.binutils pkgs.jq pkgs.qemu-user pkgs.wasmtime pkgs.stdenv.cc ];
        buildInputs = [ pkgs.mpfr pkgs.gmp ];
        ERL_FLAGS = "+S 2:2";
        ERL_CRASH_DUMP_SECONDS = "0";
        LANG = "C.UTF-8";
      } ''
        ${stageCrossSdk portableCompiler}
        ln -s ${coreMathSource} sdk/lib/exnative/core-math
        build_math_target() {
          jq --arg triple "$1" --argjson flags "$2" '.native = {triple: $triple, rustflags: $flags}' \
            ${sdkFixture}/lib/exnative/toolchain.json > sdk/lib/exnative/toolchain.json
          sdk/bin/exn build ${mathFixtures}/fixture.ex --entry NativeMathFixture.main/0 --native --release --out "$3"
        }
        build_math_target wasm32-wasip1 '[]' "$PWD/math.wasm"
        build_math_target aarch64-unknown-linux-musl ${pkgs.lib.escapeShellArg (builtins.toJSON muslRustFlags)} "$PWD/math-arm64"
        cc -std=c17 -Wall -Wextra -Werror -O2 ${mathFixtures}/mpfr-reference.c -lmpfr -lgmp -o mpfr-reference
        tail -n +2 ${mathFixtures}/accuracy-vectors.tsv | cut -f1-3 | ./mpfr-reference > mpfr-observed
        tail -n +2 ${mathFixtures}/accuracy-vectors.tsv | cut -f4 > mpfr-expected
        diff -u mpfr-expected mpfr-observed
        bash ${mathFixtures}/check.sh ${cliHelpersFor "math"}/cli-helpers.sh ${mathFixtures} ${applicationPaths "m2-math" mathApplications} \
          "$PWD/math.wasm" "$PWD/math-arm64" ${gnuLoader} "${gnuLibraryPath}" ${applicationNotices} ${mathApplications.musl.src}
        touch "$out"
      '';
      patternFixtures = ./tests/m3;
      patternSources = builtins.path {
        path = patternFixtures;
        name = "m3";
        filter = path: _: !(pkgs.lib.hasSuffix ".sh" path);
      };
      conditionLoop = applicationFor patternFixtures "conditionals" "NativeCondScope.loop/0" bigintVendor;
      patternApplications = {
        aliases = applicationFor patternFixtures "aliases" "NativePatternAliases.main/0" null;
        tuple-unions = applicationFor patternFixtures "tuple-unions" "NativeTupleUnions.main/0" null;
        recursive-maps = applicationFor patternFixtures "recursive-maps" "NativeRecursiveMaps.main/0" bigintVendor;
        bindings = applicationFor patternFixtures "bindings" "NativeBindings.main/0" null;
        special-names = applicationFor patternFixtures "special-names" "NativeSpecialNames.main/0" null;
        with-struct-patterns = applicationFor patternFixtures "with" "NativeWith.struct_patterns/0" null;
        with-rescued-term = applicationFor patternFixtures "with" "NativeWith.rescued_term/0" null;
        binding-error = applicationFor patternFixtures "bindings" "NativeBindings.missing/0" null;
        nested-binding-error = applicationFor patternFixtures "bindings" "NativeBindings.nested_failure/0" null;
        case = applicationFor patternFixtures "case" "NativeCase.main/0" null;
        composite-key = applicationFor patternFixtures "case" "NativeCase.composite_key/0" null;
        captures = applicationFor patternFixtures "captures" "NativeCaptures.main/0" null;
        apply = applicationFor patternFixtures "apply" "NativeApplyProbe.main/0" bigintVendor;
        capture-arity = applicationFor patternFixtures "captures" "NativeCaptures.arity/0" null;
        compound-failure = applicationFor patternFixtures "case" "NativeCase.compound_failure/0" null;
        source-match-frames = applicationFor patternFixtures "source-frames" "NativeMatchFrames.main/0" null;
        tuple-guards = applicationFor patternFixtures "tuple-guards" "NativeTupleArity.main/0" null;
        tuple-guard-invalid = applicationFor patternFixtures "tuple-guard-invalid" "NativeTupleInvalidGuard.main/0" null;
        bit-size-guard = applicationFor patternFixtures "bit-size-guard" "NativeBitSizeGuard.main/0" null;
        bit-size-message = applicationFor patternFixtures "bit-size-message" "NativeBitSizeMessage.main/0" null;
        map-size-guard = applicationFor patternFixtures "map-size" "NativeMapSize.main/0" null;
        map-size-rescue = applicationFor patternFixtures "map-size" "NativeMapSize.rescued/0" null;
        map-key-guard = applicationFor patternFixtures "map-key-guard" "NativeMapKeyGuard.main/0" null;
        length-guard = applicationFor patternFixtures "length-guard" "NativeLengthGuard.main/0" null;
        map-failure = applicationFor patternFixtures "case" "NativeCase.map_failure/0" null;
        cleanup = applicationFor patternFixtures "cleanup" "NativeCleanup.main/0" null;
        cleanup-else = applicationFor patternFixtures "cleanup" "NativeCleanup.else_result/0" null;
        cleanup-rescue = applicationFor patternFixtures "cleanup" "NativeCleanup.rescued/0" null;
        cleanup-rescue-value = applicationFor patternFixtures "cleanup" "NativeCleanup.rescued_value/0" bigintVendor;
        bound-rescue-list = applicationFor patternFixtures "bound-rescue-list" "NativeBoundRescueList.main/0" bigintVendor;
        bound-rescue-mixed = applicationFor patternFixtures "bound-rescue-list" "NativeBoundRescueList.mixed/0" bigintVendor;
        bound-rescue-typed = applicationFor patternFixtures "bound-rescue-list" "NativeBoundRescueList.typed/0" bigintVendor;
        bound-rescue-shadowed = applicationFor patternFixtures "bound-rescue-list" "NativeBoundRescueList.shadowed/0" bigintVendor;
        bound-rescue-unadmitted = applicationFor patternFixtures "bound-rescue-list" "NativeBoundRescueList.unadmitted/0" bigintVendor;
        bound-catch-all = applicationFor patternFixtures "bound-catch-all" "NativeBoundCatchAll.main/0" null;
        bound-catch-all-ordered = applicationFor patternFixtures "bound-catch-all" "NativeBoundCatchAll.ordered/0" null;
        bound-catch-all-without-error = applicationFor patternFixtures "bound-catch-all" "NativeBoundCatchAll.without_error/0" null;
        bound-catch-all-shadowed = applicationFor patternFixtures "bound-catch-all-shadowed" "NativeShadowedCatchAll.main/0" null;
        bound-rescue-div-small = applicationFor patternFixtures "bound-rescue-division" "NativeBoundRescueDivision.small/0" null;
        bound-rescue-div-big = applicationFor patternFixtures "bound-rescue-division" "NativeBoundRescueDivision.big/0" bigintVendor;
        bound-rescue-div-promoted = applicationFor patternFixtures "bound-rescue-division" "NativeBoundRescueDivision.quotient_at_limit/0" bigintVendor;
        arithmetic-blame-small = applicationFor patternFixtures "arithmetic-blame" "NativeArithmeticBlame.small/0" null;
        arithmetic-blame-wide = applicationFor patternFixtures "arithmetic-blame" "NativeArithmeticBlame.wide/0" bigintVendor;
        float-multiply-blame = applicationWith patternFixtures "float-multiply-blame" "NativeFloatMultiplyBlame.main/0" {
          ryu = floatShort;
        };
        nil-arithmetic = applicationWith patternFixtures "nil-arithmetic" "NativeNilArithmetic.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        bound-rescue-structural = applicationFor patternFixtures "bound-rescue-structural" "NativeBoundRescueStructural.main/0" null;
        cleanup-match-terms = applicationFor patternFixtures "cleanup" "NativeCleanup.rescued_match_terms/0" null;
        cleanup-throw = applicationFor patternFixtures "cleanup" "NativeCleanup.caught_throw/0" null;
        cleanup-throw-payload = applicationFor patternFixtures "cleanup" "NativeCleanup.caught_payload/0" bigintVendor;
        cleanup-exit = applicationFor patternFixtures "cleanup" "NativeCleanup.caught_exit/0" bigintVendor;
        terminate-exit = applicationFor patternFixtures "cleanup" "NativeCleanup.terminates/0" bigintVendor;
        raise-error = applicationFor patternFixtures "cleanup" "NativeCleanup.explicit_raise/0" null;
        argument-error = applicationFor patternFixtures "cleanup" "NativeCleanup.argument_error/0" null;
        uncaught-argument-error = applicationFor patternFixtures "cleanup" "NativeCleanup.uncaught_argument_error/0" null;
        conditionals = applicationFor patternFixtures "conditionals" "NativeConditionals.main/0" null;
        cond-error = applicationFor patternFixtures "conditionals" "NativeConditionals.missing/0" null;
        cond-scope = applicationFor patternFixtures "conditionals" "NativeCondScope.main/0" null;
        functions = applicationFor patternFixtures "functions" "NativeFunctionClauses.main/0" null;
        function-missing = applicationFor patternFixtures "functions" "NativeFunctionClauses.missing/0" null;
        caught-calls = applicationFor patternFixtures "caught-calls" "NativeCaughtCalls.main/0" bigintVendor;
        function-clause-rescue = applicationFor patternFixtures "function-clause" "NativeFunctionClauseRescue.main/0" bigintVendor;
        direct-arity = applicationFor patternFixtures "direct-arity" "NativeDirectArity.main/0" null;
        map-dot-main = applicationFor patternFixtures "map-dot" "NativeMapDot.main/0" null;
        map-dot-rescue = applicationFor patternFixtures "map-dot" "NativeMapDot.rescued/0" null;
        map-dot-catch = applicationFor patternFixtures "map-dot" "NativeMapDot.caught/0" null;
        map-dot-guard = applicationFor patternFixtures "map-dot" "NativeMapDot.guarded/0" null;
        map-dot-monitor = applicationTargetWith "actor" patternFixtures "map-dot" "NativeMapDot.monitored/0" {
          inherit actorVendor;
        };
        rescue-arity = applicationFor patternFixtures "direct-arity" "NativeDirectArity.rescue_error/0" null;
        catch-arity = applicationFor patternFixtures "direct-arity" "NativeDirectArity.catch_error/0" null;
        monitor-arity = applicationTargetWith "actor" patternFixtures "direct-arity" "NativeDirectArity.monitored/0" {
          inherit actorVendor;
        };
        guard-coverage = applicationFor patternFixtures "guard-coverage" "NativeGuardCoverage.main/0" null;
        guard-aliases = applicationFor patternFixtures "guard-coverage" "NativeGuardCoverage.aliases/0" null;
        guard-overlap = applicationFor patternFixtures "guard-coverage" "NativeGuardCoverage.overlap/0" null;
        guard-negated = applicationFor patternFixtures "guard-coverage" "NativeGuardCoverage.negated/0" null;
        raw-catch = applicationFor patternFixtures "raw-catch" "NativeRawCatch.main/0" bigintVendor;
        narrowed-catch = applicationFor patternFixtures "raw-catch" "NativeRawCatch.narrow/0" bigintVendor;
        dynamic-catch = applicationFor patternFixtures "raw-catch" "NativeRawCatch.dynamic/0" bigintVendor;
        guards = applicationFor patternFixtures "guards" "NativeTypeGuards.main/0" null;
        binary-guard-arguments = applicationFor patternFixtures "guards" "NativeTypeGuards.binary_part_arguments/0" null;
        bit-size-arguments = applicationFor patternFixtures "guards" "NativeTypeGuards.size_arguments/0" null;
        lists = applicationFor patternFixtures "lists" "NativeListPatterns.main/0" null;
        list-access = applicationFor patternFixtures "lists" "NativeListPatterns.access/0" null;
        list-access-error = applicationFor patternFixtures "lists" "NativeListPatterns.access_error/0" null;
        list-unions = applicationFor patternFixtures "list-unions" "NativeListUnions.main/0" null;
        raising-calls = applicationFor patternFixtures "raising-calls" "NativeRaisingCalls.main/0" null;
        maps = applicationFor patternFixtures "maps" "NativeMapPatterns.main/0" null;
        missing = applicationFor patternFixtures "case" "NativeCase.missing/0" null;
        segment = applicationFor patternFixtures "case" "NativeCase.segment/0" null;
        strict = applicationFor patternFixtures "strict-booleans" "NativeStrictBooleans.main/0" null;
        strict-and = applicationFor patternFixtures "strict-booleans" "NativeStrictBooleans.invalid_and/0" null;
        strict-or = applicationFor patternFixtures "strict-booleans" "NativeStrictBooleans.invalid_or/0" null;
        strict-not = applicationFor patternFixtures "strict-booleans" "NativeStrictBooleans.invalid_not/0" null;
        "with" = applicationFor patternFixtures "with" "NativeWith.main/0" null;
        with-nested = applicationFor patternFixtures "with" "NativeWith.nested/0" null;
        with-else-error = applicationFor patternFixtures "with" "NativeWith.unmatched_else/0" null;
        with-match-error = applicationFor patternFixtures "with" "NativeWith.bad_assignment/0" null;
      };
      m3Case = pkgs.runCommand "exnative-m3-case-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${./tests/m3/check.sh} ${cliHelpersFor "case"}/cli-helpers.sh ${patternSources} ${applicationPaths "m3-case" patternApplications} ${./tests/m3/check-runtime.sh}
        export ERL_FLAGS="+S 2:2"
        elixir -r ${patternSources}/conditionals.ex -e "NativeCondScope.loop()" -- 1000000 > cond-loop-beam.out
        (ulimit -s 256; ${conditionLoop} 1000000) > cond-loop-native.out
        grep -Fx done cond-loop-beam.out
        diff -u cond-loop-beam.out cond-loop-native.out
        touch "$out"
      '';
      tailFixtures = ./tests/m4;
      debugTail = entry: applicationWith tailFixtures "cycles" entry {
        cargoVendor = bigintVendor;
        release = false;
      };
      consApp = mode: release: applicationTargetWith mode tailFixtures "cons" "ConsLoop.main/0"
        ({ inherit release; } // (if mode == "actor"
          then { actorVendor = actorBigintVendor; }
          else { cargoVendor = bigintVendor; }));
      tailApplications = {
        cons-native = consApp "native" true;
        cons-native-debug = consApp "native" false;
        cons-actor = consApp "actor" true;
        cons-actor-debug = consApp "actor" false;
        tail-cycles = applicationFor tailFixtures "cycles" "NativeTailCycles.main/0" bigintVendor;
        tail-cycles-debug = debugTail "NativeTailCycles.main/0";
        tail-inferred = applicationFor tailFixtures "cycles" "NativeTailCycles.inferred_conditionals/0" bigintVendor;
        tail-capture = applicationFor tailFixtures "cycles" "NativeTailCycles.indirect/0" bigintVendor;
        tail-choice = applicationFor tailFixtures "cycles" "NativeTailCycles.indirect_choice/0" bigintVendor;
        tail-choice-debug = debugTail "NativeTailCycles.indirect_choice/0";
        tail-replace = applicationFor tailFixtures "cycles" "NativeTailCycles.replace_state/0" bigintVendor;
        tail-replace-debug = debugTail "NativeTailCycles.replace_state/0";
        tail-layouts = applicationFor tailFixtures "cycles" "NativeTailCycles.changing_layout/0" bigintVendor;
        tail-layouts-debug = debugTail "NativeTailCycles.changing_layout/0";
        tail-results = applicationFor tailFixtures "cycles" "NativeTailResults.main/0" bigintVendor;
        tail-results-debug = debugTail "NativeTailResults.main/0";
        ordinary-recursion = applicationFor tailFixtures "cycles" "NativeTailCycles.nontail_entry/0" bigintVendor;
      };
      m4Tail = pkgs.runCommand "exnative-m4-tail-check" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq rust ];
      } ''
        rustc ${tailFixtures}/stack-control.rs --edition=2024 --target ${target} \
          -Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes -o stack-control
        HOME="$TMPDIR" ERL_FLAGS='+S 2:2' elixir -r ${tailFixtures}/cons.ex -e 'ConsLoop.main()' > cons.reference
        diff -u ${tailFixtures}/cons.expected cons.reference
        bash ${./tests/m4/check.sh} ${cliHelpersFor "tail"}/cli-helpers.sh ${tailFixtures} ${applicationPaths "m4-tail" tailApplications} "$PWD/stack-control"
        touch "$out"
      '';
      bitFixtures = ./tests/m5;
      bitApplications = {
        binary-codec = applicationWith ./examples "binary-codec" "ExNativeBinaryCodec.main/0" {
          cargoVendor = bigintVendor;
        };
        small-codec = applicationWith ./examples "binary-codec" "ExNativeBinaryCodec.main/0" {
          cargoVendor = bigintVendor;
          inherit smallSysroot;
        };
        bit-slices = applicationFor bitFixtures "bit-slices" "NativeBitstringSlices.main/0" null;
        bit-order = applicationFor bitFixtures "bit-slices" "NativeBitstringSlices.ordering/0" null;
        decoded-segments = applicationFor bitFixtures "decoded-segments" "NativeDecodedSegments.main/0" null;
        float-text = applicationWith bitFixtures "float-text" "NativeFloatText.main/0" {
          ryu = floatShort;
          cargoVendor = bigintVendor;
        };
        construction = applicationFor bitFixtures "construction" "NativeBitConstruction.main/0" bigintVendor;
        construction-negative = applicationFor bitFixtures "construction" "NativeBitConstruction.negative/0" null;
        construction-short = applicationFor bitFixtures "construction" "NativeBitConstruction.short/0" null;
        construction-unit = applicationFor bitFixtures "construction" "NativeBitConstruction.invalid_unit/0" null;
        encoding = applicationFor bitFixtures "encoding" "NativeBitEncoding.main/0" bigintVendor;
        encoding-width = applicationFor bitFixtures "encoding" "NativeBitEncoding.invalid_float/0" null;
        encoding-scalar = applicationFor bitFixtures "encoding" "NativeBitEncoding.invalid_scalar/0" null;
        chardata = applicationFor bitFixtures "chardata" "NativeChardata.main/0" null;
        word-sigil = applicationFor bitFixtures "chardata" "NativeChardata.word_sigil/0" null;
        word-sigil-charlists = applicationFor bitFixtures "chardata" "NativeChardata.word_sigil_charlists/0" null;
        trim-edges = applicationFor bitFixtures "chardata" "NativeChardata.trim_edges/0" null;
        trim-empty-pattern = applicationFor bitFixtures "chardata" "NativeChardata.trim_empty_pattern/0" null;
        chardata-list = applicationFor bitFixtures "chardata" "NativeChardata.bad_list/0" null;
        chardata-invalid-segments = applicationFor bitFixtures "chardata" "NativeChardata.invalid_segments/0" null;
        chardata-binary = applicationFor bitFixtures "chardata" "NativeChardata.bad_binary/0" null;
        chardata-puts = applicationFor bitFixtures "chardata" "NativeChardata.bad_puts/0" null;
        calendar = applicationFor bitFixtures "chardata" "NativeChardata.calendar/0" null;
        graphemes = applicationFor bitFixtures "graphemes" "NativeGraphemes.main/0" graphemeVendor;
        grapheme-clip = applicationWith ./examples "grapheme-clip" "ExNativeGraphemeClip.main/0" {
          cargoVendor = bigintGraphemeVendor;
        };
        grapheme-slices = applicationFor bitFixtures "graphemes" "NativeGraphemes.slices/0" graphemeVendor;
        grapheme-big = applicationFor bitFixtures "graphemes" "NativeGraphemes.big/0" bigintGraphemeVendor;
        regex = applicationWith bitFixtures "regex" "NativeRegexFixture.main/0" { pcre2 = regexPcre2.out; };
        regex-replace = applicationWith bitFixtures "regex-replace" "NativeRegexReplace.main/0" { pcre2 = regexPcre2.out; };
        regex-replace-callback = applicationWith bitFixtures "regex-replace" "NativeRegexReplace.callbacks/0" { pcre2 = regexPcre2.out; };
        regex-invalid = applicationWith bitFixtures "regex" "NativeRegexFixture.invalid/0" { pcre2 = regexPcre2.out; };
        regex-captures = applicationWith bitFixtures "regex" "NativeRegexFixture.captures/0" { pcre2 = regexPcre2.out; };
        regex-captures-invalid = applicationWith bitFixtures "regex" "NativeRegexFixture.invalid_capture/0" { pcre2 = regexPcre2.out; };
        regex-options = applicationWith bitFixtures "regex" "NativeRegexFixture.capture_options/0" { pcre2 = regexPcre2.out; };
        regex-options-named = applicationWith bitFixtures "regex" "NativeRegexFixture.named_selection/0" { pcre2 = regexPcre2.out; };
        regex-options-duplicates = applicationWith bitFixtures "regex" "NativeRegexFixture.duplicate_names/0" { pcre2 = regexPcre2.out; };
        regex-options-named-maps = applicationWith bitFixtures "regex" "NativeRegexFixture.named_maps/0" { pcre2 = regexPcre2.out; };
        regex-dynamic = applicationWith bitFixtures "regex" "NativeRegexFixture.dynamic_compile/0" { pcre2 = regexPcre2.out; };
        regex-dynamic-invalid = applicationWith bitFixtures "regex" "NativeRegexFixture.invalid_dynamic_compile/0" { pcre2 = regexPcre2.out; };
        regex-dynamic-result = applicationWith bitFixtures "regex" "NativeRegexFixture.compile_result/0" { pcre2 = regexPcre2.out; };
        regex-limits = applicationWith bitFixtures "regex" "NativeRegexFixture.limits/0" { pcre2 = regexPcre2.out; };
        regex-stacks = applicationWith bitFixtures "regex-stacks" "NativeRegexStacks.main/0" { pcre2 = regexPcre2.out; };
        regex-dynamic-floats = applicationWith bitFixtures "float-text" "NativeFloatText.regex/0" {
          pcre2 = regexPcre2.out;
          ryu = floatShort;
        };
        regex-dynamic-values = applicationWith bitFixtures "regex" "NativeRegexFixture.dynamic_values/0" {
          pcre2 = regexPcre2.out;
          cargoVendor = bigintVendor;
        };
        regex-options-invalid = applicationWith bitFixtures "regex" "NativeRegexFixture.invalid_offset/0" {
          pcre2 = regexPcre2.out;
          cargoVendor = bigintVendor;
        };
        binary-search = applicationFor bitFixtures "regex" "NativeRegexFixture.bytes_only/0" null;
        slices = applicationFor bitFixtures "slices" "NativeBitSlices.main/0" null;
        pinned-prefixes = applicationFor bitFixtures "slices" "NativeBitSlices.pinned_prefixes/0" null;
        slice-large = applicationFor bitFixtures "slices" "NativeBitSlices.edge_sizes/0" bigintVendor;
        slice-expressions = applicationFor bitFixtures "slices" "NativeBitSlices.size_expressions/0" bigintVendor;
        binary-part = applicationFor bitFixtures "slices" "NativeBitSlices.parts/0" null;
        binary-part-buffer = applicationFor bitFixtures "buffer-views" "NativeAlignedBufferViews.main/0" null;
        binary-part-errors = applicationFor bitFixtures "slices" "NativeBitSlices.invalid_part/0" bigintVendor;
        invalid-text = applicationFor bitFixtures "raw-bytes" "NativeRawBytes.invalid_text/0" null;
        raw-bytes = applicationFor bitFixtures "raw-bytes" "NativeRawBytes.main/0" null;
        segments = applicationFor bitFixtures "segments" "NativeBitFields.main/0" null;
        widths = applicationFor bitFixtures "segments" "NativeBitFields.widths/0" null;
        bit-bindings = applicationFor bitFixtures "bit-bindings" "NativeBitBindings.main/0" null;
        bit-construction-order = applicationFor bitFixtures "bit-bindings" "NativeBitBindings.construction_order/0" null;
        wide-integers = applicationFor bitFixtures "wide-integers" "NativeWideBitIntegers.main/0" bigintVendor;
        wide-wildcard = applicationFor bitFixtures "wide-integers" "NativeWideBitIntegers.skip/0" null;
        bit-population = applicationFor bitFixtures "population" "NativePopulationFold.main/0" bigintVendor;
        fast-path-fields = applicationFor bitFixtures "fast-paths" "NativeBinaryFastPaths.main/0" bigintVendor;
        fast-path-literals = applicationFor bitFixtures "fast-paths" "NativeBinaryFastPaths.literals/0" bigintVendor;
        fast-path-appends = applicationFor bitFixtures "fast-paths" "NativeBinaryFastPaths.appends/0" bigintVendor;
      };
      regexActorCheck =
        let
          ordinary = { pcre2 = regexPcre2.out; actorVendor = actorBigintVendor; };
          messages = applicationTargetWith "actor" bitFixtures "regex-actors" "RegexActors.run/0" ordinary;
          defaults = applicationTargetWith "actor" ./tests/project "regex-defaults" "RegexDefaults.run/0" ordinary;
          reasons = applicationTargetWith "actor" ./tests/project "regex-clause" "RegexClause.observed/0" ordinary;
          exits = applicationTargetWith "actor" bitFixtures "regex-reasons" "RegexReasons.run/0" ordinary;
        in pkgs.runCommand "exnative-regex-actors" {
          nativeBuildInputs = [ elixir beam.erlang ];
          ERL_FLAGS = "+S 2:2";
          LANG = "C.UTF-8";
        } ''
          elixir -r ${bitFixtures}/regex-actors.ex -e 'RegexActors.run()' -- '^(a)$' > messages.expected
          elixir -r ${./tests/project/regex-defaults.ex} -e 'RegexDefaults.run()' -- '^(a)$' > defaults.expected
          grep -Fx '{true, ~r/b/}' defaults.expected
          elixir -r ${./tests/project/regex-clause.ex} \
            -e ':logger.set_primary_config(:level, :none); RegexClause.observed()' > reasons.expected
          test "$(wc -l < reasons.expected)" = 11
          elixir -r ${bitFixtures}/regex-reasons.ex \
            -e ':logger.set_primary_config(:level, :none); RegexReasons.run()' > exits.expected
          test "$(wc -l < exits.expected)" = 12
          for workers in 1 4; do
            export EXN_WORKER_THREADS=$workers
            ${messages} '^(a)$' > messages.out
            diff -u messages.expected messages.out
            ${defaults} '^(a)$' > defaults.out
            diff -u defaults.expected defaults.out
            ${reasons} > reasons.out 2> reports
            diff -u reasons.expected reasons.out
            # Two of the seven identical calls forward the original stack,
            # one with a literal reason and one with the caught reason.
            test "$(grep -Fxc '** (FunctionClauseError) no function clause matching in RegexClause.only/2' reports)" = 10
            test "$(grep -Fc 'RegexClause.only(~r/a/, :other)' reports)" = 7
            grep -F 'RegexClause.only({:held, [%{key: ~r/a/}]}, :other)' reports
            grep -F 'RegexClause.only({~r/a/, "a"}, :other)' reports
            ${exits} > exits.out 2> exit-reports
            diff -u exits.expected exits.out
            grep -F ':erlang.map_get(:other, %{key: ~r/a/i})' exit-reports
          done
          touch "$out"
        '';
      arm64JitSharing = pkgs.runCommand "exnative-arm64-jit-sharing" {
        nativeBuildInputs = [ crossRust pkgs.qemu ];
      } ''
        cp ${./tests/m5/regex-sharing.rs} sharing.rs
        cp ${./crates/exnative-cli/src/runtime/regex.rs} regex.rs
        cp ${./crates/exnative-expander/src/regex/matching/pcre.rs} pcre.rs
        cp ${./crates/exnative-expander/src/regex/matching/scan.rs} scan.rs
        cp ${./crates/exnative-cli/src/runtime/regex_scan.rs} regex_scan.rs
        cp ${./crates/exnative-cli/src/runtime/regex_jit.rs} regex_jit.rs
        rustc --edition=2024 -O --cfg 'feature="regex-jit"' sharing.rs \
          --target ${arm64Target} -Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes \
          -L native=${arm64JitPcre2.out}/lib -o arm64
        qemu-aarch64 ./arm64
        touch "$out"
      '';
      regexJitCheck =
        let
          fixture = applicationWith bitFixtures "regex" "NativeRegexFixture.jit/0";
          interpreted = fixture { pcre2 = regexPcre2.out; };
          ordinaryActor = applicationTargetWith "actor" bitFixtures "regex" "NativeRegexFixture.ordinary_actor/0" {
            pcre2 = regexPcre2.out;
            actorVendor = actorBigintVendor;
          };
          selected = applicationWith bitFixtures "regex" "NativeRegexFixture.selected_jit/0" {
            pcre2 = (jitRuntime.buildRegexPcre2 pkgs.pkgsMusl).out;
          };
          actor = applicationTargetWith "actor" bitFixtures "regex" "NativeRegexFixture.selected_jit/0" {
            pcre2 = (jitRuntime.buildRegexPcre2 pkgs.pkgsMusl).out;
            actorVendor = actorBigintVendor;
          };
          handles = applicationTargetWith "actor" bitFixtures "regex-actors" "RegexActors.selected/0" {
            pcre2 = (jitRuntime.buildRegexPcre2 pkgs.pkgsMusl).out;
            actorVendor = actorBigintVendor;
          };
          defaults = applicationTargetWith "actor" ./tests/project "regex-defaults" "RegexDefaults.selected/0" {
            pcre2 = (jitRuntime.buildRegexPcre2 pkgs.pkgsMusl).out;
            actorVendor = actorBigintVendor;
          };
          sharing = pkgs.runCommandCC "exnative-regex-sharing" {
            nativeBuildInputs = [ rust ];
          } ''
            cp ${./tests/m5/regex-sharing.rs} sharing.rs
            cp ${./crates/exnative-cli/src/runtime/regex.rs} regex.rs
            cp ${./crates/exnative-expander/src/regex/matching/pcre.rs} pcre.rs
            cp ${./crates/exnative-expander/src/regex/matching/scan.rs} scan.rs
            cp ${./crates/exnative-cli/src/runtime/regex_scan.rs} regex_scan.rs
            cp ${./crates/exnative-cli/src/runtime/regex_jit.rs} regex_jit.rs
            rustc --edition=2024 -O --cfg 'feature="regex-jit"' sharing.rs \
              -L native=${(jitRuntime.buildRegexPcre2 pkgs).out}/lib -o glibc
            rustc --edition=2024 -O --cfg 'feature="regex-jit"' sharing.rs \
              --target x86_64-unknown-linux-musl -L native=${(jitRuntime.buildRegexPcre2 pkgs.pkgsMusl).out}/lib -o musl
            ./glibc
            ./musl
            touch "$out"
          '';
        in pkgs.runCommand "exnative-regex-jit" {
          nativeBuildInputs = [ independentCompiler elixir beam.erlang ];
          ERL_FLAGS = "+S 2:2";
          LANG = "C.UTF-8";
        } ''
          test -f ${sharing}
          test -f ${regexActorCheck}
          cat > handles.expected <<'OUT'
          {:ok, #ExNative.Regex<~r/a\/b/i>}
          {#ExNative.Regex<~r/^(a)$/i>, ~r/^(a)$/i}
          {true, #ExNative.Regex<~r/^(a)$/i>, ["A", "A"]}
          false
          ["A", "A"]
          nil
          {true, ["Z", "Z"]}
          {:stopped, true}
          ["A", "A"]
          {:bad, ~r/^(a)$/i, #ExNative.Regex<~r/^(a)$/i>}
          {RegexActors, :only, [#ExNative.Regex<~r/^(a)$/i>, "^(a)$"]}
          {RegexActors, :only, [#ExNative.RegexProgram<opaque>, "^(a)$"]}
          {RegexActors, :only, ["text", "^(a)$"]}
          OUT
          printf '%s\n' '{true, #ExNative.Regex<~r/b/>}' '{true, ["A", "A"]}' > defaults.expected
          for workers in 1 4; do
            EXN_WORKER_THREADS=$workers ${handles} '^(a)$' > handles.out
            diff -u handles.expected handles.out
            EXN_WORKER_THREADS=$workers ${defaults} '^(a)$' > defaults.out
            diff -u defaults.expected defaults.out
          done
          printf 'compiled\ntrue\n' > expected-ordinary
          ${ordinaryActor} '^a$' > ordinary
          diff -u expected-ordinary ordinary
          cat > boundaries.ex <<'EX'
          defmodule Boundaries do
            @compile {:no_warn_undefined, ExNative.Regex}
            def plain, do: Regex.run(ExNative.Regex.jit!(~r/a/), "a")
            def fast, do: ExNative.Regex.match?(~r/a/, "a")
            def twice, do: ExNative.Regex.jit!(ExNative.Regex.jit!(~r/a/))
            def valid, do: ExNative.Regex.match?(ExNative.Regex.jit!(~r/a/), "a")
          end
          EX
          for entry in plain fast twice; do
            status=0
            exn check boundaries.ex --native --entry Boundaries.$entry/0 2> type.err || status=$?
            test "$status" = 1
            grep -F 'error[EXN-TYPE]' type.err
          done
          test -f ${arm64JitSharing}
          bash ${./tests/m5/regex-fallback.sh}
          exn check boundaries.ex --native --entry Boundaries.valid/0 --platform wasm32-wasip1 2> target.err
          grep -F 'PCRE2 JIT is unavailable for wasm32-wasip1' target.err
          status=0
          exn check boundaries.ex --native --entry Boundaries.valid/0 --platform wasm32-wasip1 --warnings-as-errors 2> strict.err || status=$?
          test "$status" = 1
          grep -F 'error[EXN-WARNINGS]' strict.err
          printf -v repeated '%032768d' 0
          args=('^a(b)c$' "''${repeated//0/a}")
          elixir -r ${bitFixtures}/regex.ex -e 'NativeRegexFixture.jit()' -- "''${args[@]}" > expected
          ${interpreted} "''${args[@]}" > plain
          diff -u expected plain
          grep -Fx 'false' expected
          sed -n '4p' expected | grep -Fx true
          sed -n '5p' expected | grep -F 'reached :match_limit,'
          sed -n '6p' expected | grep -F 'reached :match_limit_recursion,'
          # Only the selected alias ignores the interpreter depth limit.
          # On x86-64 32768 captures fit the growing stack. Twice that
          # retries in bytecode, where the depth limit applies again.
          ${selected} '(*LIMIT_DEPTH=1)^(a)$' "''${args[1]}" > selected
          {
            echo true
            sed -n '6p' expected
            printf '%s\n' false '["a", "a"]' nil '{:error, "PCRE2 JIT does not support this pattern"}' \
              '{:ok, #ExNative.Regex<~r/a\/b/i>}' true true
            sed -n '6s/(a)/(a)+/p' expected
            sed -n '5p' expected
            sed -n '6p' expected
          } > expected-selected
          diff -u expected-selected selected
          ${actor} '(*LIMIT_DEPTH=1)^(a)$' "''${args[1]}" > selected-actor
          diff -u expected-selected selected-actor
          status=0
          ${actor} '(*NO_JIT)^a$' a > disabled.out 2> disabled.err || status=$?
          test "$status" = 1
          grep -F '** (RuntimeError) PCRE2 JIT is disabled for this pattern' disabled.err
          grep -F 'NativeRegexFixture.make_jit/1' disabled.err
          for app in ${interpreted} ${selected}; do
            status=0
            "$app" '(' a > bad.out 2> bad.err || status=$?
            test "$status" = 1
            grep -Fx '** (Regex.CompileError) missing closing parenthesis at position 1' bad.err
          done
          touch "$out"
        '';
      m5FixedSegments = pkgs.runCommand "exnative-m5-fixed-segments-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq pkgs.binutils ];
      } ''
        test -f ${regexJitCheck}
        bash ${./tests/m5/check.sh} ${cliHelpersFor "bit-segments"}/cli-helpers.sh ${bitFixtures} ${applicationPaths "m5-fixed-segments" bitApplications} ${./examples}
        touch "$out"
      '';
      comprehensionFixtures = ./tests/m6;
      comprehensionApplications = {
        event-index = applicationWith ./examples "event-index" "ExNativeEventIndex.main/0" {
          cargoVendor = bigintVendor;
        };
        comprehensions = applicationFor comprehensionFixtures "comprehensions" "NativeComprehensions.main/0" null;
        binary-generators = applicationFor comprehensionFixtures "binary-generators" "NativeBinaryGenerators.main/0" null;
        dynamic-generators = applicationFor comprehensionFixtures "dynamic-generators" "NativeDynamicGenerators.main/0" null;
        external-width = applicationFor comprehensionFixtures "dynamic-generators" "NativeDynamicGenerators.external_width/0" bigintVendor;
        wide-ranges = applicationFor comprehensionFixtures "comprehensions" "NativeComprehensions.wide_ranges/0" bigintVendor;
        map-generators = applicationFor comprehensionFixtures "comprehensions" "NativeComprehensions.maps/0" bigintVendor;
        reductions = applicationFor comprehensionFixtures "reductions" "NativeReductions.main/0" bigintVendor;
        reduce-mismatch = applicationFor comprehensionFixtures "reductions" "NativeReductions.mismatch/0" null;
        reduce-layouts = applicationFor comprehensionFixtures "reductions" "NativeReductions.layouts/0" null;
        unique = applicationFor comprehensionFixtures "options" "NativeCollectionOptions.unique/0" null;
        into = applicationFor comprehensionFixtures "options" "NativeCollectionOptions.into/0" null;
        custom-collectable = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.main/0" null;
        custom-empty = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.empty/0" null;
        mixed-enumerable = applicationFor comprehensionFixtures "mixed-enumerable" "NativeMixedEnumerable.main/0" bigintVendor;
        enumerable-branches = applicationFor comprehensionFixtures "enumerable-branches" "NativeEnumerableBranches.main/0" bigintVendor;
        enumerable-mixed-cleanup = applicationFor comprehensionFixtures "enumerable-mixed-cleanup" "NativeMixedCleanupEntry.main/0" bigintVendor;
        nested-cleanup = applicationFor comprehensionFixtures "nested-cleanup" "NativeNestedCleanupEntry.main/0" null;
        scoped-enumerable = applicationFor comprehensionFixtures "scoped-enumerable" "NativeScopedEnumerableEntry.main/0" null;
        scoped-result = applicationFor comprehensionFixtures "scoped-enumerable" "NativeScopedResultEntry.main/0" null;
        enumerable-result = applicationFor comprehensionFixtures "enumerable-result" "NativeEnumerableResult.main/0" null;
        for-enumerable-result = applicationFor comprehensionFixtures "enumerable-result" "NativeEnumerableResult.comprehension/0" null;
        enumerable-transform = applicationFor comprehensionFixtures "enumerable-transform" "NativeEnumerableTransform.main/0" null;
        collector-choice = applicationFor comprehensionFixtures "collector-choice" "NativeCollectorChoiceEntry.main/0" bigintVendor;
        collector-union = applicationFor comprehensionFixtures "collector-union" "NativeCollectorUnionEntry.main/0" bigintVendor;
        custom-enumerable = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.enumerable/0" null;
        delegated-enumerable = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.delegated_enum/0" null;
        protocol-delegate = applicationFor comprehensionFixtures "protocol-delegate" "NativeProtocolDelegate.main/0" bigintVendor;
        source-enumerable-reduce = applicationFor comprehensionFixtures "source-enumerable-reduce" "NativeOwnReductionProbe.main/0" bigintVendor;
        source-enumerable-for = applicationFor comprehensionFixtures "source-enumerable-reduce" "NativeOwnReductionProbe.comprehension/0" null;
        source-enumerable-for-builtins = applicationFor comprehensionFixtures "source-enumerable-reduce" "NativeOwnReductionProbe.comprehension_builtins/0" null;
        source-enumerable-range-shadow = applicationFor comprehensionFixtures "source-enumerable-range-shadow" "NativeSourceEnumerableRange.main/0" null;
        guarded-enumerable = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.guarded_enum/0" null;
        enumerable-completion = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.post_effect/0" bigintVendor;
        enumerable-take = applicationFor comprehensionFixtures "enumerable-take" "NativeEnumerableTake.main/0" null;
        enumerable-slice = applicationFor comprehensionFixtures "enumerable-slice" "NativeEnumerableSlice.main/0" null;
        enumerable-list-slice = applicationFor comprehensionFixtures "enumerable-slice" "NativeEnumerableSlice.list_callback/0" null;
        enumerable-runtime-slice = applicationFor comprehensionFixtures "enumerable-runtime-slice" "NativeEnumerableRuntimeSlice.main/0" bigintVendor;
        enumerable-cleanup = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.enumerable_cleanup/0" null;
        changing-collector = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.changing_collector/0" null;
        enum-map = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.mapping/0" null;
        enum-map-join = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.joining/0" null;
        enum-string-join = applicationWith comprehensionFixtures "string-join" "NativeStringJoin.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        string-split = applicationFor comprehensionFixtures "string-split" "NativeStringSplit.main/0" graphemeVendor;
        string-split-literal = applicationFor comprehensionFixtures "string-split" "NativeStringSplit.literal/0" null;
        binary-prefix = applicationFor comprehensionFixtures "binary-prefix" "NativePrefix.main/0" null;
        binary-prefix-literal = applicationFor comprehensionFixtures "binary-prefix" "NativePrefix.literal/0" null;
        regex-split = applicationWith comprehensionFixtures "regex-split" "NativeRegexSplit.main/0" { pcre2 = regexPcre2.out; };
        regex-scan = applicationWith comprehensionFixtures "regex-scan" "NativeRegexScan.main/0" {
          cargoVendor = bigintVendor;
          pcre2 = regexPcre2.out;
        };
        map-new = applicationWith comprehensionFixtures "regex-scan" "NativeMapBuild.main/0" {
          cargoVendor = bigintVendor;
          pcre2 = regexPcre2.out;
        };
        enum-each = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.each/0" null;
        enum-filter = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.filtering/0" null;
        enum-find-index = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.finding_index/0" null;
        enum-split-with = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.partitioning/0" null;
        list-layouts = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.list_layouts/0" bigintVendor;
        enum-reduce = applicationFor comprehensionFixtures "collectable" "NativeCustomCollection.reducing/0" null;
        into-bits = applicationFor comprehensionFixtures "options" "NativeCollectionOptions.bits/0" null;
        filter-bindings = applicationFor comprehensionFixtures "filters" "NativeFilterBindings.main/0" bigintVendor;
        filter-mismatch = applicationFor comprehensionFixtures "filters" "NativeFilterBindings.mismatch/0" null;
      };
      m6Comprehensions = pkgs.runCommand "exnative-m6-comprehensions-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${./tests/m6/check.sh} ${cliHelpersFor "comprehensions"}/cli-helpers.sh ${comprehensionFixtures} ${applicationPaths "m6-comprehensions" comprehensionApplications} ${./examples/event-index.ex}
        touch "$out"
      '';
      pruningFixtures = pkgs.runCommand "exnative-expanded-pruning-fixtures" { } ''
        mkdir "$out"
        cat ${comprehensionFixtures}/collectable.ex ${./tests/m7/unreached.ex} > "$out/collectable.ex"
        cat ${./tests/m7/actors.ex} ${./tests/m7/unreached-actors.ex} > "$out/actors.ex"
      '';
      pruningApplications = {
        # Both compilations use the same logical source name for the byte comparison.
        original = applicationWith comprehensionFixtures "collectable" "NativeCustomCollection.filtering/0" { relativeSource = true; };
        expanded = applicationWith pruningFixtures "collectable" "NativeCustomCollection.filtering/0" { relativeSource = true; };
        specialization = applicationWith ./tests/m7 "specialization" "NativePrunedLayouts.main/0" { cargoVendor = bigintVendor; };
        actor-original = applicationTargetWith "actor" ./tests/m7 "actors" "NativePrunedActor.main/0" { inherit actorVendor; relativeSource = true; };
        actor-expanded = applicationTargetWith "actor" pruningFixtures "actors" "NativePrunedActor.main/0" { inherit actorVendor; relativeSource = true; };
      };
      m7Pruning = pkgs.runCommand "exnative-m7-pruning-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${./tests/m7/check.sh} ${cliHelpersFor "pruning"}/cli-helpers.sh ${pruningFixtures} ${./tests/m7/specialization.ex} ${applicationPaths "m7-pruning" pruningApplications}
        touch "$out"
      '';
      actorVendor = pkgs.rustPlatform.importCargoLock { lockFile = ./tests/m8/Cargo.lock; };
      # Actor programs that also use big integers, as the project check's
      # actor fixtures do through captured library code.
      actorBigintVendor = pkgs.symlinkJoin {
        name = "exnative-actor-bigint-vendor";
        paths = [ actorVendor bigintVendor ];
      };
      actorBigintGraphemeVendor = pkgs.symlinkJoin {
        name = "exnative-actor-bigint-grapheme-vendor";
        paths = [ actorBigintVendor graphemeVendor ];
      };
      networkVendor = pkgs.rustPlatform.importCargoLock {
        lockFile = ./crates/exnative-cli/src/runtime/Cargo.net.lock;
      };
      tlsVendor = pkgs.rustPlatform.importCargoLock {
        lockFile = ./crates/exnative-tls/Cargo.lock;
      };
      networkFixtures = ./tests/networking;
      networkApplications = {
        passive-tcp = applicationTargetWith "actor" networkFixtures "passive-tcp" "NativePassiveTcp.main/0" { actorVendor = networkVendor; };
        shared-listener = applicationTargetWith "actor" networkFixtures "shared-listener" "NativeSharedTcpListener.main/0" { actorVendor = networkVendor; };
        shutdown-tcp = applicationTargetWith "actor" networkFixtures "shutdown-tcp" "NativeTcpShutdown.main/0" { actorVendor = networkVendor; };
        reuseaddr-tcp = applicationTargetWith "actor" networkFixtures "reuseaddr-tcp" "NativeTcpReuseaddr.main/0" { actorVendor = networkVendor; };
        iodata-tcp = applicationTargetWith "actor" networkFixtures "iodata-tcp" "NativeTcpIodata.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        ipv6-tcp = applicationTargetWith "actor" networkFixtures "ipv6-tcp" "NativeTcpIpv6.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        http-loopback = applicationTargetWith "actor" ./examples "http-loopback" "ExNativeHttpLoopback.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        passive-udp = applicationTargetWith "actor" networkFixtures "passive-udp" "NativePassiveUdp.main/0" { actorVendor = networkVendor; };
        shared-udp = applicationTargetWith "actor" networkFixtures "shared-udp" "NativeSharedUdp.main/0" { actorVendor = networkVendor; };
        ipv6-udp = applicationTargetWith "actor" networkFixtures "ipv6-udp" "NativeUdpIpv6.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        inet-dns = applicationTargetWith "actor" networkFixtures "inet-dns" "NativeInetDns.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        host-names = applicationTargetWith "actor" networkFixtures "host-names" "NativeHostNames.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        socket-owner = applicationTargetWith "actor" networkFixtures "socket-owner" "NativeSocketOwner.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        socket-options = applicationTargetWith "actor" networkFixtures "socket-options" "NativeSocketOptions.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        socket-buffers = applicationTargetWith "actor" networkFixtures "socket-buffers" "NativeSocketBuffers.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        socket-endings = applicationTargetWith "actor" networkFixtures "socket-endings" "NativeSocketEndings.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        active-tcp = applicationTargetWith "actor" networkFixtures "active-tcp" "NativeActiveTcp.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        active-owner = applicationTargetWith "actor" networkFixtures "active-owner" "NativeActiveOwner.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        active-udp = applicationTargetWith "actor" networkFixtures "active-udp" "NativeActiveUdp.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        tcp-packet = applicationTargetWith "actor" networkFixtures "tcp-packet" "NativeTcpPacket.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        tcp-lines = applicationTargetWith "actor" networkFixtures "tcp-lines" "NativeTcpLines.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        file-sendfile = applicationTargetWith "actor" networkFixtures "file-sendfile" "NativeFileSendfile.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        send-queue = applicationTargetWith "actor" networkFixtures "send-queue" "NativeSendQueue.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        send-queue-ends = applicationTargetWith "actor" networkFixtures "send-queue" "NativeSendQueue.ends/0" { actorVendor = networkVendor; };
        reset-race = applicationTargetWith "actor" networkFixtures "reset-race" "NativeResetRace.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        inet-stats = applicationTargetWith "actor" networkFixtures "inet-stats" "NativeInetStats.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        inet-errors = applicationTargetWith "actor" networkFixtures "inet-errors" "NativeInetErrors.main/0" { actorVendor = networkVendor; };
        inet-errors-native = applicationTargetWith "native" networkFixtures "inet-errors" "NativeInetErrors.main/0" { };
        inet-text = applicationTargetWith "actor" networkFixtures "inet-text" "NativeInetText.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        inet-text-native = applicationTargetWith "native" networkFixtures "inet-text" "NativeInetText.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        decode-packet = applicationTargetWith "actor" networkFixtures "decode-packet" "NativeDecodePacket.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        decode-packet-native = applicationTargetWith "native" networkFixtures "decode-packet" "NativeDecodePacket.main/0" {
          cargoVendor = bigintVendor;
        };
        decode-http = applicationTargetWith "actor" networkFixtures "decode-http" "NativeDecodeHttp.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
        decode-http-native = applicationTargetWith "native" networkFixtures "decode-http" "NativeDecodeHttp.main/0" {
          cargoVendor = bigintVendor;
        };
        http-server = applicationTargetWith "actor" networkFixtures "http-server" "NativeHttpServer.main/0" {
          actorVendor = networkVendor;
          cargoVendor = bigintVendor;
        };
      };
      tlsStartup = import ./nix/tls-startup.nix {
        inherit pkgs builder bigintVendor tlsVendor independentCompiler independentGeneratedRust elixir;
        erlang = beam.erlang;
      };
      tlsPolicy = import ./nix/tls-policy.nix {
        inherit pkgs rust elixir tlsStartup;
        erlang = beam.erlang;
      };
      actorNetworking = pkgs.runCommand "exnative-actor-networking-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${networkFixtures}/check.sh ${cliHelpersFor "networking"}/cli-helpers.sh ${networkFixtures} ${applicationPaths "actor-networking" networkApplications}
        touch "$out"
      '';
      m8Mailbox = pkgs.runCommand "exnative-m8-mailbox-check" {
        nativeBuildInputs = [ rust ];
      } ''
        cp ${./tests/m8/Cargo.toml} Cargo.toml
        cp ${./tests/m8/Cargo.lock} Cargo.lock
        cp ${./tests/m8/mailbox.rs} mailbox.rs
        cp ${./crates/exnative-cli/src/runtime/ets.rs} ets.rs
        cat ${./crates/exnative-cli/src/runtime/actor.rs} > actor.rs
        cp ${./crates/exnative-cli/src/runtime/supervisor.rs} supervisor.rs
        cat ${./crates/exnative-cli/src/runtime/random.rs} ${./crates/exnative-cli/src/runtime/random_process.rs} > random_runtime.rs
        cat >> random_runtime.rs <<'EOF'
        #[path = "${./tests/m8/process_random.rs}"]
        mod tests;
        EOF
        cat >> actor.rs <<'EOF'
        #[cfg(feature = "actor-aliases")]
        include!("${./crates/exnative-cli/src/runtime/process_alias.rs}");
        #[cfg(feature = "actor-aliases")]
        include!("${./crates/exnative-cli/src/runtime/process_monitor.rs}");
        #[cfg(feature = "actor-global")]
        include!("${./crates/exnative-cli/src/runtime/global_names.rs}");
        #[cfg(feature = "actor-timers")]
        include!("${./crates/exnative-cli/src/runtime/process_timer.rs}");
        #[cfg(feature = "actor-ets")]
        #[path = "ets.rs"]
        mod ets;
        #[cfg(feature = "actor-ets")]
        include!("${./crates/exnative-cli/src/runtime/actor_tables.rs}");
        #[cfg(all(test, feature = "actor-ets"))]
        #[path = "${./tests/m8/actor_ets.rs}"]
        mod actor_ets_tests;
        #[cfg(all(test, feature = "actor-ets"))]
        type EtsValue = actor_ets_tests::Event;

        #[cfg(all(test, feature = "actor-timers"))]
        #[path = "${./tests/m8/process_timer.rs}"]
        mod process_timer_tests;
        EOF
        cat >> actor.rs <<'EOF'
        #[cfg(test)]
        #[path = "supervisor.rs"]
        mod supervisor;
        #[cfg(test)]
        #[path = "${./crates/exnative-cli/src/runtime/gen_server.rs}"]
        mod gen_server;
        #[cfg(test)]
        #[path = "${./tests/m8/gen_server_call.rs}"]
        mod gen_server_call_tests;
        include!("${./crates/exnative-cli/src/runtime/actor_wake.rs}");
        #[cfg(test)]
        #[path = "${./tests/m8/actor_wake.rs}"]
        mod actor_wake_tests;
        #[cfg(all(test, feature = "actor-aliases"))]
        #[path = "${./tests/m8/self_monitor.rs}"]
        mod self_monitor_tests;
        #[cfg(feature = "actor-saved-calls")]
        include!("${./crates/exnative-cli/src/runtime/saved_calls.rs}");
        #[cfg(all(test, feature = "actor-saved-calls"))]
        #[path = "${./tests/m8/saved_calls.rs}"]
        mod saved_calls_tests;
        #[cfg(feature = "actor-status")]
        include!("${./crates/exnative-cli/src/runtime/actor_status.rs}");
        #[cfg(all(test, feature = "actor-status"))]
        #[path = "${./tests/m8/actor_status.rs}"]
        mod actor_status_tests;
        #[cfg(test)]
        mod hibernation_tests {
            include!("${./tests/m8/hibernate.rs}");
            mod hibernate {
                include!("${./crates/exnative-cli/src/runtime/hibernate.rs}");
            }
        }

        #[cfg(test)]
        impl<M> Inbox<M> {
            pub(super) fn for_test(id: ActorId) -> (Self, Pid<M>) {
                Self::new(id, #[cfg(feature = "actor-aliases")] Arc::new(Mutex::new(AliasRegistry::new())))
            }
        }

        #[cfg(all(test, feature = "actor-aliases"))]
        impl<M: Clone> Inbox<M> {
            pub(super) async fn receive<T>(
                &mut self,
                deadline: Deadline,
                select: impl FnMut(&M) -> Option<T>,
            ) -> Option<T> {
                self.receive_following_signals(deadline, select, |references| {
                    assert!(references.is_empty());
                }).await
            }
        }
        EOF
        export CARGO_HOME="$TMPDIR/cargo"
        mkdir "$CARGO_HOME"
        cat > "$CARGO_HOME/config.toml" <<'EOF'
        [source.crates-io]
        replace-with = "vendored"
        [source.vendored]
        directory = "${actorVendor}"
        EOF
        export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes"
        ${progressLimit} 60 2m cargo test --frozen --target ${target}
        ${progressLimit} 60 2m cargo test --frozen --target ${target} --features actor-aliases
        ${progressLimit} 60 2m cargo test --frozen --target ${target} --features actor-aliases,actor-timers,actor-ets
        ${progressLimit} 60 2m cargo test --frozen --target ${target} --features actor-global
        ${progressLimit} 60 2m cargo test --frozen --target ${target} --features actor-random
        ${progressLimit} 60 2m cargo test --frozen --target ${target} --features actor-saved-calls
        ${progressLimit} 60 2m cargo test --frozen --target ${target} --features actor-status
        touch "$out"
      '';
      actorPanicSource = independentGeneratedRust "actor-panic-probe" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/m8/release-panic.ex} --entry NativeReleasePanic.main/0 --actor --out-dir "$out"
        substituteInPlace "$out/src/main.rs" --replace-fail 'fn main() ->' 'fn source_main() ->'
        printf '\n' >> "$out/src/main.rs"
        cat ${./tests/m8/release-panic.rs} >> "$out/src/main.rs"
      '';
      actorPanic = builder {
        src = actorPanicSource;
        inherit actorVendor;
        cargoVendor = bigintVendor;
      };
      actorFaultProbe = pkgs.pkgsMusl.stdenv.mkDerivation {
        pname = "exnative-actor-fault-probe";
        version = "0";
        dontUnpack = true;
        buildPhase = ''
          "$CC" -std=c11 -O2 -Wall -Wextra -Werror -c ${./tests/m8/fault.c} -o fault.o
          "$AR" rcs libexnative-fault.a fault.o
          "$CC" -std=c11 -O2 -Wall -Wextra -Werror -static ${./tests/m8/expect-segv.c} -o expect-segv
        '';
        installPhase = ''
          mkdir -p "$out"
          cp libexnative-fault.a expect-segv "$out/"
        '';
      };
      independentPid = applicationTargetWith "actor" ./tests/m8 "pid" "NativeActorPid.main/0" {
        inherit actorVendor;
        cargoVendor = bigintVendor;
      };
      independentProcesses = applicationTargetWith "actor" ./tests/m8 "processes" "NativeActorProcesses.main/0" {
        inherit actorVendor;
        cargoVendor = bigintVendor;
      };
      independentTupleSize = applicationTargetWith "actor" ./tests/m9 "tuple-size" "NativeActorTupleSize.main/0" {
        inherit actorVendor;
      };
      actorApplications = {
        pid = independentPid;
        processes = independentProcesses;
        wait = applicationTargetWith "actor" ./tests/m8 "wait" "NativeActorWait.main/0" {
          inherit actorVendor;
          cargoVendor = bigintVendor;
        };
        selective = applicationTargetWith "actor" ./tests/m8 "selective" "NativeSelective.main/0" {
          inherit actorVendor;
          cargoVendor = bigintVendor;
        };
        list-transfer = applicationTargetWith "actor" ./tests/m8 "list-transfer" "NativeListTransfer.main/0" {
          inherit actorVendor;
          cargoVendor = bigintVendor;
        };
        monitor-tuple-tag = applicationTargetWith "actor" ./tests/m8 "monitor-tuple-tag" "NativeMonitorTupleTag.main/0" {
          inherit actorVendor;
          cargoVendor = bigintVendor;
        };
        panic = actorPanic;
        fault = applicationTargetWith "actor" ./tests/m8 "fault" "NativeActorFault.main/0" {
          inherit actorVendor;
          cArchives = [ "${actorFaultProbe}/libexnative-fault.a" ];
        };
        lifecycle = applicationTargetWith "actor" ./examples "actor-lifecycle" "ExNativeActorLifecycle.main/0" {
          inherit actorVendor;
          cargoVendor = bigintVendor;
        };
        mandelbrot = applicationTargetWith "actor" ./examples "parallel-mandelbrot" "ExNativeParallelMandelbrot.main/0" {
          inherit actorVendor;
          cargoVendor = bigintVendor;
        };
      };
      m8Actors = pkgs.runCommand "exnative-m8-actor-source-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${./tests/m8/check.sh} ${./tests/m8} ${./examples} ${applicationPaths "m8-actors" actorApplications} ${actorFaultProbe}/expect-segv
        touch "$out"
      '';
      actorTransferSource = independentGeneratedRust "actor-transfer-measurement" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/m8/mailbox-loop.ex} --entry NativeMailboxLoop.main/0 --actor --out-dir "$out"
        substituteInPlace "$out/src/main.rs" --replace-fail 'fn main() ->' 'fn measured_main() ->'
        cat ${./tests/m8/allocations.rs} >> "$out/src/main.rs"
      '';
      actorTransferCheck = release: let
        profile = if release then "release" else "debug";
        executable = builder {
          src = actorTransferSource;
          inherit release actorVendor;
          cargoVendor = bigintVendor;
        };
      in pkgs.runCommand "exnative-m8-actor-transfers-${profile}" {
      } ''
        bash ${./tests/m8/transfers.sh} ${cliHelpersFor "actor-transfers-${profile}"}/cli-helpers.sh ${executable} ${profile} > "$out" && cat "$out"
      '';
      # Programs change a value in place if nothing else uses it: what they
      # allocate grows far slower than a copy at each step would
      # (tests/in-place/check.sh).
      inPlaceSource = independentGeneratedRust "in-place-measurement" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/in-place/map-updates.ex} --entry NativeInPlaceUpdates.main/0 --native --out-dir "$out"
        substituteInPlace "$out/src/main.rs" --replace-fail 'fn main() ->' 'fn measured_main() ->'
        cat ${./tests/m8/allocations.rs} >> "$out/src/main.rs"
      '';
      inPlaceGrowthSource = independentGeneratedRust "in-place-growth" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/in-place/growth.ex} --entry NativeInPlaceGrowth.main/0 --actor --out-dir "$out"
        substituteInPlace "$out/src/main.rs" --replace-fail 'fn main() ->' 'fn measured_main() ->'
        cat ${./tests/in-place/bytes.rs} >> "$out/src/main.rs"
      '';
      inPlaceAliasesSource = independentGeneratedRust "in-place-aliases" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/in-place/growth.ex} --entry NativeInPlaceGrowth.aliases/0 --actor --out-dir "$out"
      '';
      # Eight programs find each fault that was planted in the analysis
      # (tests/in-place/random-states.lua).
      inPlaceRandomStates = pkgs.runCommand "exnative-in-place-random-states" {
        nativeBuildInputs = [ pkgs.luajit ];
      } ''
        mkdir "$out"
        luajit ${./tests/in-place/random-states.lua} 1 8 > "$out/random-states.ex"
      '';
      inPlaceRandomSource = independentGeneratedRust "in-place-random-states" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${inPlaceRandomStates}/random-states.ex --entry NativeRandomStates.main/0 --native --out-dir "$out"
      '';
      inPlaceUpdates = let
        executable = src: builder {
          inherit src actorVendor;
          cargoVendor = bigintVendor;
        };
        updates = builder {
          src = inPlaceSource;
          cargoVendor = bigintVendor;
        };
      in pkgs.runCommand "exnative-in-place-updates" {
        nativeBuildInputs = [ elixir beam.erlang ];
      } ''
        bash ${./tests/in-place}/check.sh ${cliHelpersFor "in-place-updates"}/cli-helpers.sh ${updates} \
          ${executable inPlaceGrowthSource} ${executable inPlaceAliasesSource} \
          ${builder { src = inPlaceRandomSource; cargoVendor = bigintVendor; }} ${inPlaceRandomStates}/random-states.ex > "$out" && cat "$out"
      '';
      binaryServersSource = independentGeneratedRust "binary-servers" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/binary-pieces/servers.ex} --entry NativeBinaryPieces.main/0 --actor --out-dir "$out"
        substituteInPlace "$out/src/main.rs" --replace-fail 'fn main() ->' 'fn measured_main() ->'
        cat ${./tests/in-place/bytes.rs} >> "$out/src/main.rs"
      '';
      binaryOperationsSource = independentGeneratedRust "binary-operations" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/binary-pieces/operations.ex} --entry NativeBinaryOperations.main/0 --native --out-dir "$out"
      '';
      # The same program with values of two bytes and more in pieces.
      binaryShortPiecesSource = pkgs.runCommand "exnative-generated-binary-short-pieces" { } ''
        cp -r ${binaryOperationsSource} "$out"
        chmod -R u+w "$out"
        substituteInPlace "$out/src/main.rs" \
          --replace-fail 'const SHORTEST_IN_PIECES: usize = 2048;' 'const SHORTEST_IN_PIECES: usize = 2;'
      '';
      binaryPieces = let
        executable = src: builder { inherit src; cargoVendor = bigintVendor; };
      in pkgs.runCommand "exnative-binary-pieces" {
        nativeBuildInputs = [ elixir beam.erlang ];
      } ''
        bash ${./tests/binary-pieces}/check.sh ${cliHelpersFor "binary-pieces"}/cli-helpers.sh \
          ${executable binaryOperationsSource} ${executable binaryShortPiecesSource} \
          ${builder { src = binaryServersSource; inherit actorVendor; cargoVendor = bigintVendor; }} > "$out" && cat "$out"
      '';
      mapServersSource = independentGeneratedRust "map-servers" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/large-maps/servers.ex} --entry NativeLargeMaps.main/0 --actor --out-dir "$out"
        substituteInPlace "$out/src/main.rs" --replace-fail 'fn main() ->' 'fn measured_main() ->'
        cat ${./tests/in-place/bytes.rs} >> "$out/src/main.rs"
      '';
      mapOperationsSource = independentGeneratedRust "map-operations" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/large-maps/operations.ex} --entry NativeMapOperations.main/0 --native --out-dir "$out"
      '';
      # The same program, which shares the parts of every map that has an index.
      mapShortLimitSource = pkgs.runCommand "exnative-generated-map-short-limit" { } ''
        cp -r ${mapOperationsSource} "$out"
        chmod -R u+w "$out"
        substituteInPlace "$out/src/main.rs" \
          --replace-fail 'const LONGEST_COPIED: usize = 32;' 'const LONGEST_COPIED: usize = 1;'
      '';
      largeMaps = let
        executable = src: builder { inherit src; cargoVendor = bigintVendor; };
      in pkgs.runCommand "exnative-large-maps" {
        nativeBuildInputs = [ elixir beam.erlang ];
      } ''
        bash ${./tests/large-maps}/check.sh ${cliHelpersFor "large-maps"}/cli-helpers.sh \
          ${executable mapOperationsSource} ${executable mapShortLimitSource} \
          ${builder { src = mapServersSource; inherit actorVendor; cargoVendor = bigintVendor; }} > "$out" && cat "$out"
      '';
      equalMapsSource = independentGeneratedRust "equal-maps" {
        nativeBuildInputs = [ independentCompiler ];
        ERL_FLAGS = "+S 2:2";
      } ''
        exnative emit-rust ${./tests/map-order/equal.ex} --entry EqualMaps.main/0 --native --out-dir "$out"
      '';
      equalMaps = pkgs.runCommand "exnative-equal-maps" {
        nativeBuildInputs = [ elixir beam.erlang ];
      } ''
        bash ${./tests/map-order}/check.sh ${cliHelpersFor "map-order"}/cli-helpers.sh \
          ${builder { src = equalMapsSource; cargoVendor = bigintVendor; ryu = floatShort; }} > "$out" && cat "$out"
      '';
      m8ActorTransfers = pkgs.runCommand "exnative-m8-actor-transfers" { } ''
        mkdir "$out"
        cp ${actorTransferCheck false} "$out/debug"
        cp ${actorTransferCheck true} "$out/release"
      '';
      processApplications = {
          references = applicationTargetWith "actor" ./tests/m9 "references" "NativeActorReferences.main/0" {
            inherit actorVendor;
          };
          registry = applicationTargetWith "actor" ./tests/m9 "registry" "NativeActorRegistry.main/0" {
            inherit actorVendor;
          };
          monitors = applicationTargetWith "actor" ./tests/m9 "monitors" "NativeActorMonitors.main/0" {
            inherit actorVendor;
          };
          process-dictionary = applicationTargetWith "actor" ./tests/m9 "process-dictionary" "NativeActorDictionary.main/0" {
            inherit actorVendor;
          };
          signals = applicationTargetWith "actor" ./tests/m9 "signals" "NativeActorSignals.main/0" {
            inherit actorVendor;
          };
          reasons = applicationTargetWith "actor" ./tests/m9 "reasons" "NativeActorReasons.main/0" {
            inherit actorVendor;
          };
          races = applicationTargetWith "actor" ./tests/m9 "races" "NativeActorRaces.main/0" {
            inherit actorVendor;
          };
          isolation = applicationTargetWith "actor" ./tests/m9 "isolation" "NativeActorIsolation.main/0" {
            inherit actorVendor;
          };
          messages = applicationTargetWith "actor" ./tests/m9 "messages" "NativeActorMessages.main/0" {
            inherit actorVendor;
          };
          no-return = applicationTargetWith "actor" ./tests/m9 "no-return" "NoReturnServer.main/0" {
            inherit actorVendor;
            cargoVendor = bigintVendor;
          };
          arithmetic-failures = applicationTargetWith "actor" ./tests/m9 "failures" "NativeActorFailures.arithmetic/0" {
            inherit actorVendor;
            cargoVendor = bigintVendor;
          };
          anonymous-frames = applicationTargetWith "actor" ./tests/m9 "failures" "NativeActorFailures.distinct_frames/0" {
            inherit actorVendor;
          };
          same-line-frames = applicationTargetWith "actor" ./tests/m9 "failures" "NativeActorFailures.same_line_frames/0" {
            inherit actorVendor;
          };
          captured-same-line-frames = applicationTargetWith "actor" ./tests/m9 "failures" "NativeActorFailures.captured_same_line_frames/0" {
            inherit actorVendor;
          };
          local-call-frames = applicationTargetWith "actor" ./tests/m9 "local-call-frames" "NativeLocalCallFrame.main/0" {
            inherit actorVendor;
          };
          tuple-frames = applicationTargetWith "actor" ./tests/m9 "tuple-frames" "NativeTupleFrames.main/0" {
            inherit actorVendor;
          };
          match-failures = applicationTargetWith "actor" ./tests/m9 "failures" "NativeActorFailures.matched/0" {
            inherit actorVendor;
          };
          with-failures = applicationTargetWith "actor" ./tests/m9 "failures" "NativeActorFailures.with_frames/0" {
            inherit actorVendor;
          };
          with-frame-identity = applicationTargetWith "actor" ./tests/m9 "with-frame-identity" "NativeWithFrameIdentity.main/0" {
            inherit actorVendor;
          };
          bad-boolean = applicationTargetWith "actor" ./tests/m9 "bad-boolean" "NativeBadBoolean.main/0" {
            inherit actorVendor;
          };
          bad-boolean-local = applicationTargetWith "actor" ./tests/m9 "bad-boolean" "NativeBadBoolean.main/0" {
            inherit actorVendor;
            absoluteLocalSource = true;
          };
          rescue-bad-boolean = applicationFor ./tests/m9 "bad-boolean" "NativeBadBoolean.rescue_bindings/0" null;
          monitor-map-key = applicationTargetWith "actor" ./tests/m9 "map-key" "NativeMapKey.monitor_key/0" {
            inherit actorVendor;
          };
          catch-bad-function = applicationFor ./tests/m9 "bad-function" "NativeBadFunction.caught/0" null;
          monitor-bad-function = applicationTargetWith "actor" ./tests/m9 "bad-function" "NativeBadFunction.monitored/0" {
            inherit actorVendor;
          };
          monitor-map-update = applicationTargetWith "actor" ./tests/m9 "map-update-frames" "NativeMapUpdateFrame.main/0" {
            actorVendor = actorBigintVendor;
          };
          monitor-map-key-argument = applicationTargetWith "actor" ./tests/m9 "map-key-argument" "NativeMapKeyArgument.main/0" {
            inherit actorVendor;
          };
          monitor-list-length = applicationTargetWith "actor" ./tests/m9 "list-length" "NativeActorListLength.main/0" {
            inherit actorVendor;
          };
          monitor-tuple-size = independentTupleSize;
          monitor-tuple-element = applicationTargetWith "actor" ./tests/m9 "tuple-element" "NativeActorTupleElement.main/0" {
            inherit actorVendor;
          };
          runtime-tuple-element = applicationFor ./tests/m9 "runtime-tuple-element" "NativeRuntimeTupleElement.main/0" bigintVendor;
          handled-tuple-element = applicationFor ./tests/m9 "runtime-tuple-element" "NativeRuntimeTupleElement.handled/0" bigintVendor;
          monitor-runtime-tuple-element = applicationTargetWith "actor" ./tests/m9 "runtime-tuple-element" "NativeRuntimeTupleElement.monitored/0" {
            inherit actorVendor;
            cargoVendor = bigintVendor;
          };
          monitor-atom-binary = applicationTargetWith "actor" ./tests/m9 "atom-binary" "NativeActorAtomBinary.main/0" {
            inherit actorVendor;
          };
          monitor-bit-size = applicationTargetWith "actor" ./tests/m9 "bit-size" "NativeActorBitSize.main/0" {
            inherit actorVendor;
          };
          monitor-binary-part = applicationTargetWith "actor" ./tests/m9 "binary-part" "NativeActorBinaryPart.main/0" {
            inherit actorVendor;
            cargoVendor = bigintVendor;
          };
          monitor-binary-part-pair = applicationTargetWith "actor" ./tests/m9 "binary-part-pair" "NativeActorBinaryPartPair.main/0" {
            inherit actorVendor;
            cargoVendor = bigintVendor;
          };
          monitor-binary-part-union = applicationTargetWith "actor" ./tests/m9 "binary-part-union" "NativeActorBinaryPartUnion.main/0" {
            inherit actorVendor;
            cargoVendor = bigintVendor;
          };
          monitor-map-size = applicationTargetWith "actor" ./tests/m9 "map-size" "NativeActorMapSize.main/0" {
            inherit actorVendor;
          };
          monitor-branch-closure = applicationTargetWith "actor" ./tests/m9 "branch-closure" "BranchClosureProbe.main/0" {
            inherit actorVendor;
          };
          monitor-integer-branch-closure = applicationTargetWith "actor" ./tests/m9 "integer-branch-closure" "IntegerBranchClosureProbe.main/0" {
            inherit actorVendor;
          };
          monitor-mixed-branch-closure = applicationTargetWith "actor" ./tests/m9 "mixed-branch-closure" "MixedBranchClosureProbe.main/0" {
            inherit actorVendor;
          };
          monitor-binary-branch-closure = applicationTargetWith "actor" ./tests/m9 "binary-branch-closure" "NativeBinaryBranchClosure.main/0" {
            inherit actorVendor;
          };
          rescue-map-key = applicationFor ./tests/m9 "map-key" "NativeMapKey.rescue_key/0" null;
          monitor-cond = applicationTargetWith "actor" ./tests/m9 "cond-clause" "NativeCondClause.monitor_cond/0" {
            inherit actorVendor;
          };
          monitor-receive-timeout = applicationTargetWith "actor" ./tests/m9 "receive-timeout" "NativeActorReceiveTimeout.main/0" {
            inherit actorVendor;
            cargoVendor = bigintVendor;
          };
          rescue-cond = applicationFor ./tests/m9 "cond-clause" "NativeCondClause.rescue_cond/0" null;
          monitor-function-clause = applicationTargetWith "actor" ./tests/m9 "function-clause" "NativeFunctionClause.monitor_clause/0" {
            inherit actorVendor;
          };
          failures = applicationTargetWith "actor" ./tests/m9 "failures" "NativeActorFailures.main/0" {
            inherit actorVendor;
            cargoVendor = bigintVendor;
          };
      };
      m9Processes = pkgs.runCommand "exnative-m9-processes-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${./tests/m9/check.sh} ${cliHelpersFor "local-processes"}/cli-helpers.sh ${./tests/m9} ${applicationPaths "m9-processes" processApplications}
        touch "$out"
      '';
      etfWorker = applicationWith ./examples "etf-worker" "ExNativeEtfWorker.main/0" { cargoVendor = bigintVendor; };
      supervisorApplication = applicationTargetWith "actor" ./tests/m10 "strategies" "NativeSupervisorOracle.main/0" {
        inherit actorVendor;
        cargoVendor = bigintVendor;
      };
      m10Supervision = pkgs.runCommand "exnative-m10-supervision-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${./tests/m10/check.sh} ${cliHelpersFor "supervision"}/cli-helpers.sh ${independentCompiler}/bin/exn ${./tests/m10/strategies.ex} ${supervisorApplication}
        touch "$out"
      '';
      etfBinaryWorker = applicationWith ./examples "etf-binary-worker" "ExNativeEtfBinaryWorker.main/0" { cargoVendor = null; };
      etfIntegerWorker = applicationWith ./examples "etf-integer-worker" "ExNativeEtfIntegerWorker.main/0" { cargoVendor = bigintVendor; };
      etfAtomWorker = applicationWith ./examples "etf-atom-worker" "ExNativeEtfAtomWorker.main/0" { cargoVendor = null; };
      etfTermWorker = applicationWith ./examples "etf-term-worker" "ExNativeEtfTermWorker.main/0" { cargoVendor = bigintVendor; };
      primeJobWorker = applicationWith ./examples "prime-job" "ExNativePrimeJob.main/0" { cargoVendor = bigintVendor; };
      # The extractor and its selection only, so unrelated fixture edits do not
      # regenerate the upstream fixtures.
      # Native extraction sees only the literal selection and assertion
      # macros. The pinned reference runner lives in a separate input.
      upstreamSources = pkgs.lib.fileset.toSource {
        root = ./tests/upstream;
        fileset = pkgs.lib.fileset.unions [ ./tests/upstream/selection.exs ./tests/upstream/assertions.ex ];
      };
      upstreamExtractor = pkgs.lib.fileset.toSource {
        root = ./tests/upstream;
        fileset = pkgs.lib.fileset.unions [ ./tests/upstream/extract.exs ./tests/upstream/selection.exs ./tests/upstream/assertions.ex ];
      };
      # Pinned Elixir's parser output for every .ex and .exs file of the parser
      # corpus, the oracle that ExNative's own parser is compared with
      # (docs/plan_context/native-frontend.md). Tests only; nothing ships.
      # The corpus holds every Elixir file of the repository, each top-level
      # folder that has one a root of its own, so that a parser change that
      # leaves every corpus tree as it was cannot change a program any check
      # compiles from them. Evaluation fails when a tracked .ex or .exs file
      # lies outside the roots.
      parserCorpusFiles = root: pkgs.lib.fileset.fileFilter (file: file.hasExt "ex" || file.hasExt "exs") root;
      parserCorpusRootPaths = [ ./benchmarks ./crates ./examples ./frontend ./nix ./tests ];
      parserCorpusRoot = root: pkgs.lib.fileset.toSource { inherit root; fileset = parserCorpusFiles root; };
      parserCorpusFrontend = parserCorpusRoot ./frontend;
      parserCorpusTests = parserCorpusRoot ./tests;
      parserCorpusUncovered = pkgs.lib.fileset.toList (pkgs.lib.fileset.difference (parserCorpusFiles ./.)
        (pkgs.lib.fileset.unions (map parserCorpusFiles parserCorpusRootPaths)));
      # Elixir that the build generates for programs to compile: each is a
      # root of the corpus too, generated-NAME, and applicationTargetWith
      # refuses a fixture root that is neither a path in the repository nor
      # one of these.
      parserCorpusGenerated = {
        erlang-native = erlangNativeProject;
        map-path = independentMapPathFixture;
        phoenix-app = phoenixAcceptance.source;
        pruning = pruningFixtures;
        upstream = upstreamFixtures;
        upstream-direct = upstreamDirect;
      };
      # The roots, NAME=DIR each, of every comparison of the whole corpus.
      parserCorpusRoots = assert pkgs.lib.assertMsg (parserCorpusUncovered == [ ])
        "Elixir files outside the parser corpus's roots (flake.nix, parserCorpusRootPaths): ${toString parserCorpusUncovered}";
        pkgs.lib.concatStringsSep " " ([
          "benchmarks=${parserCorpusRoot ./benchmarks}"
          "control=${parserControlCases}"
          # ExNative's own Kernel (crates/exnative-expander/kernel).
          "crates=${parserCorpusRoot ./crates}"
          "elixir=${elixir.src}/lib"
          "examples=${parserCorpusRoot ./examples}"
          "frontend=${parserCorpusFrontend}"
          "nix=${parserCorpusRoot ./nix}"
          "phoenix=${phoenixAcceptance.dependencies}"
          "prepend=${parserPrependCases}"
          "snippets=${parserSnippets}"
          "tests=${parserCorpusTests}"
        ] ++ pkgs.lib.mapAttrsToList (name: source: "generated-${name}=${source}") parserCorpusGenerated);
      # A Prepend character before each character that changes how Elixir
      # reads a string-like literal (tests/parser/prepend-cases.lua).
      parserPrependCases = pkgs.runCommand "exnative-parser-prepend-cases" {
        nativeBuildInputs = [ pkgs.luajit ];
      } ''
        mkdir "$out"
        luajit ${./tests/parser/prepend-cases.lua} "$out"
      '';
      # A `?` before each control character Elixir's tokenizer reads as
      # itself and warns about, generated so that no tracked file holds
      # them (tests/parser/control-character-cases.lua).
      parserControlCases = pkgs.runCommand "exnative-parser-control-cases" {
        nativeBuildInputs = [ pkgs.luajit ];
      } ''
        mkdir "$out"
        luajit ${./tests/parser/control-character-cases.lua} "$out"
      '';
      # The source snippets of pinned Elixir's own parser and tokenizer tests,
      # one file each, so every documented case is recorded on its own.
      parserSnippets = pkgs.runCommand "exnative-parser-snippets" {
        nativeBuildInputs = [ elixir beam.erlang ];
        LANG = "C.UTF-8";
      } ''
        elixir ${./tests/parser/snippets.exs} "$out" ${elixir.src}/lib/elixir/test
      '';
      parserOracle = pkgs.runCommand "exnative-parser-oracle" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        elixir ${./tests/parser/oracle.exs} "$out" \
          ${parserCorpusRoots}
        # Every option set covers every file, and Elixir fails on exactly the
        # files the repository expects it to, in each.
        jq -e '.files > 0 and ([.option_sets[] | .ok + .error == $files] | all)' \
          --argjson files "$(jq .files "$out/summary.json")" "$out/summary.json" > /dev/null
        cmp "$out/tokens.errors" "$out/columns.errors"
        cmp "$out/tokens.errors" "$out/plain.errors"
        if ! cmp -s "$out/tokens.errors" ${./tests/parser/expected-errors.txt}; then
          diff -u ${./tests/parser/expected-errors.txt} "$out/tokens.errors" >&2 || true
          echo "parser oracle: the corpus files Elixir fails to parse changed" >&2
          exit 1
        fi
        # The parser's grapheme tables are generated from pinned OTP's own
        # Unicode data, at the version its unicode_util implements.
        elixir ${./tests/parser/grapheme_tables.exs} ${beam.erlang.src}/lib/stdlib/uc_spec grapheme_tables.rs
        if ! cmp -s grapheme_tables.rs ${./crates/exnative-syntax/src/lexer/grapheme_tables.rs}; then
          diff -u ${./crates/exnative-syntax/src/lexer/grapheme_tables.rs} grapheme_tables.rs >&2 || true
          echo "parser oracle: the grapheme tables differ from pinned OTP's Unicode data" >&2
          exit 1
        fi
        otp_unicode=$(erl -noshell -eval 'io:format("~s", [lists:join(".", [integer_to_list(N) || N <- tuple_to_list(unicode_util:spec_version())])]), halt().')
        grep -q "UNICODE_VERSION: &str = \"$otp_unicode\." grapheme_tables.rs || {
          echo "parser oracle: OTP implements Unicode $otp_unicode, the grapheme tables another version" >&2
          exit 1
        }
        # The identifier tables follow pinned Elixir's String.Tokenizer, from
        # its own Unicode data, and NFC follows pinned OTP's; the generator
        # checks them against String.Tokenizer and NFC for every code point.
        elixir ${./tests/parser/identifier_tables.exs} ${elixir.src}/lib/elixir/unicode \
          ${beam.erlang.src}/lib/stdlib/uc_spec identifier_tables.rs
        if ! cmp -s identifier_tables.rs ${./crates/exnative-syntax/src/lexer/identifier_tables.rs}; then
          diff -u ${./crates/exnative-syntax/src/lexer/identifier_tables.rs} identifier_tables.rs >&2 || true
          echo "parser oracle: the identifier tables differ from pinned Elixir's and OTP's Unicode data" >&2
          exit 1
        fi
        elixir_unicode=$(elixir -e 'IO.write(String.Unicode.version() |> Tuple.to_list() |> Enum.join("."))')
        grep -q "^pub const UNICODE_VERSION: &str = \"$elixir_unicode\";" identifier_tables.rs || {
          echo "parser oracle: Elixir implements Unicode $elixir_unicode, the identifier tables another version" >&2
          exit 1
        }
        grep -q "^pub const NFC_UNICODE_VERSION: &str = \"$otp_unicode\." identifier_tables.rs || {
          echo "parser oracle: OTP implements Unicode $otp_unicode, the normalization tables another version" >&2
          exit 1
        }
      '';
      # ExNative's own parser as its own workspace, with its tests and lints,
      # and the programs its checks run, from crates/exnative-syntax-tools.
      # The compiler links the parser as a path dependency and is not built
      # from the tools, so editing a tool rebuilds only the parser's checks.
      parserSyntax = pkgs.stdenv.mkDerivation {
        pname = "exnative-syntax";
        version = "0.1.0";
        src = pkgs.lib.fileset.toSource {
          root = ./crates;
          fileset = pkgs.lib.fileset.unions [ ./crates/exnative-syntax ./crates/exnative-syntax-tools ];
        };
        nativeBuildInputs = [ rust ];
        buildPhase = ''
          export CARGO_HOME="$TMPDIR/cargo"
          (cd exnative-syntax-tools && cargo build --offline --frozen --release)
        '';
        doCheck = true;
        checkPhase = ''
          for crate in exnative-syntax exnative-syntax-tools; do
            (cd "$crate" &&
              cargo fmt --check &&
              cargo clippy --offline --frozen --all-targets -- -D warnings &&
              cargo test --offline --frozen)
          done
        '';
        installPhase = ''
          for tool in upstream-extract parser-compare parser-reductions alias-join nfc-check token-text-check; do
            install -Dm755 "exnative-syntax-tools/target/release/$tool" "$out/bin/$tool"
          done
        '';
      };
      # ExNative's own macro expander and its compile-time evaluator, each
      # its own workspace, with their tests and lints, and the programs their
      # checks run, from crates/exnative-expander-tools. The independent
      # compiler links the same libraries without the oracle tools.
      expanderTools = pkgs.stdenv.mkDerivation {
        pname = "exnative-expander";
        version = "0.1.0";
        src = pkgs.lib.fileset.toSource {
          root = ./crates;
          fileset = pkgs.lib.fileset.unions [
            ./crates/exnative-syntax ./crates/exnative-expander ./crates/exnative-eval
            ./crates/exnative-expander-tools
          ];
        };
        nativeBuildInputs = [ rust ];
        RUSTFLAGS = "-Lnative=${frontendPcre2.out}/lib -Lnative=${regexExporter}/lib";
        buildPhase = ''
          export CARGO_HOME="$TMPDIR/cargo"
          (cd exnative-expander-tools && cargo build --offline --frozen --release)
        '';
        doCheck = true;
        # The parser's own tests and lints run in parserSyntax.
        checkPhase = ''
          "$CC" -I${pkgs.lib.getDev frontendPcre2}/include ${./tests/expander/pcre2.c} \
            ${frontendPcre2.out}/lib/libpcre2-8.a -o check-pcre2
          ./check-pcre2 ${frontendPcre2.version}
          for crate in exnative-expander exnative-eval exnative-expander-tools; do
            (cd "$crate" &&
              cargo fmt --check &&
              cargo clippy --offline --frozen --all-targets -- -D warnings &&
              cargo test --offline --frozen)
          done
        '';
        installPhase = ''
          for tool in expander-compare evaluator-compare alias-compare; do
            install -Dm755 "exnative-expander-tools/target/release/$tool" "$out/bin/$tool"
          done
        '';
      };
      # exn parse, the compiler's way to try the parser on a file, whose
      # --compare runs the compiler's pinned Elixir.
      parserExnParse = pkgs.runCommand "exnative-parser-exn-parse" {
        nativeBuildInputs = [ mixCompiler elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        export HOME="$TMPDIR"
        bash ${./tests/parser/exn-parse.sh} ${mixCompiler}/bin/exn
        touch "$out"
      '';
      # ExNative's LALR(1) table generator (decision 0013), its own workspace
      # like the parser's.
      parserLalr = pkgs.stdenv.mkDerivation {
        pname = "exnative-lalr";
        version = "0.1.0";
        src = ./crates/exnative-lalr;
        nativeBuildInputs = [ rust ];
        buildPhase = ''
          export CARGO_HOME="$TMPDIR/cargo"
          cargo build --offline --frozen --release
        '';
        doCheck = true;
        checkPhase = ''
          cargo fmt --check
          cargo clippy --offline --frozen --all-targets -- -D warnings
          cargo test --offline --frozen
        '';
        installPhase = ''
          install -Dm755 target/release/lalr-tables "$out/bin/lalr-tables"
        '';
      };
      # The parser's automaton against yecc's (decision 0013). For pinned
      # Elixir's grammar, and for a grammar with what that one leaves unused
      # (nonassociative operators, a conflict resolved by shifting), the
      # generator's tables equal, state by state, those of the parser pinned
      # OTP's yecc generates, run unmodified. The parser's committed tables
      # are what the generator writes for the pinned grammar, byte for byte,
      # and the license they carry is pinned Elixir's text.
      parserTables = pkgs.runCommand "exnative-parser-tables" {
        nativeBuildInputs = [ parserLalr elixir beam.erlang ];
        LANG = "C.UTF-8";
      } ''
        export HOME="$TMPDIR"
        if ! cmp -s ${./LICENSES/Apache-2.0.txt} ${elixir.src}/LICENSES/Apache-2.0.txt; then
          echo "parser tables: LICENSES/Apache-2.0.txt differs from pinned Elixir's license text" >&2
          exit 1
        fi
        grammar=${elixir.src}/lib/elixir/src/elixir_parser.yrl
        for g in "$grammar" ${./crates/exnative-lalr/grammars/coverage.yrl}; do
          elixir ${./tests/parser/yecc-tables.exs} "$g" yecc.tables
          lalr-tables "$g" yecc.tables 2>&1 | tee -a "$out"
          test "''${PIPESTATUS[0]}" = 0
        done
        lalr-tables "$grammar" --rust "Elixir ${elixir.version}'s lib/elixir/src/elixir_parser.yrl" > tables.rs
        if ! cmp -s tables.rs ${./crates/exnative-syntax/src/lalr/tables.rs}; then
          diff -u ${./crates/exnative-syntax/src/lalr/tables.rs} tables.rs | head -40 >&2 || true
          echo "parser tables: crates/exnative-syntax/src/lalr/tables.rs differs from what lalr-tables generates for pinned Elixir's grammar" >&2
          exit 1
        fi
      '';
      # Code adapted from upstream keeps the upstream's license notices, and
      # code named after the upstream functions it follows, or holding the
      # wording of Elixir's tokenizer messages, is marked as adapted
      # (tests/notices/check.sh, tests/notices/adapted.txt).
      upstreamNotices = pkgs.runCommand "exnative-upstream-notices" {
        src = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            ./tests/notices ./crates/exnative-syntax/src ./crates/exnative-syntax-tools/src
            ./crates/exnative-lalr/src ./crates/exnative-expander/src ./crates/exnative-eval/src
            ./crates/exnative-expander-tools/src
            # The license texts the SPDX lines name.
            ./LICENSE ./LICENSES
            # The runtime files tests/notices/adapted.txt lists; one listed
            # but left out here fails the check as missing.
            ./crates/exnative-cli/src/runtime/list_myers.rs
            ./crates/exnative-cli/src/runtime/list_myers_nested.rs
            # The frontend's Elixir scripts, which the check also scans.
            ./frontend
          ];
        };
      } ''
        bash "$src/tests/notices/check.sh" "$src" ${elixir.src} ${beam.erlang.src} | tee "$out"
        test "''${PIPESTATUS[0]}" = 0
      '';
      # The Elixir the repository's shell scripts write, which only the
      # scripts hold: tests/parser/script-elixir.lua takes each quoted heredoc
      # of it and fails on any other write of Elixir that no comment exempts
      # with a reason, and Elixir's parser and ours are compared on it as on
      # the corpus, warnings included. A check of its own, so that editing a
      # script rebuilds this alone rather than the oracle of the corpus.
      parserScriptCorpus = pkgs.runCommand "exnative-parser-script-corpus" {
        nativeBuildInputs = [ pkgs.luajit elixir beam.erlang parserSyntax ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
        scripts = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.fileFilter (file: file.hasExt "sh") ./.;
        };
      } ''
        mkdir "$out"
        mkdir -p corpus/generated
        cp -r --no-preserve=mode ${supervisorVariants} corpus/generated/supervisor-variants
        for captures in ${pkgs.lib.concatStringsSep " " (map (test: test.scriptSources) [
          independentProjects independentApplications independentStandalone
          independentEnumerable applicationFixtures.reports.native
        ])}; do
          cp -r --no-preserve=mode "$captures/." corpus/generated/
        done
        for group in corpus/generated/*; do
          test -n "$(find "$group" -type f \( -name '*.ex' -o -name '*.exs' \) -size +0c -print -quit)" || exit 1
          touch "$group/.captured"
        done
        find "$scripts" -name '*.sh' | LC_ALL=C sort > scripts.txt
        xargs luajit ${./tests/parser/script-elixir.lua} corpus "$scripts" < scripts.txt > "$out/scripts"
        cat "$out/scripts"
        elixir ${./tests/parser/oracle.exs} oracle scripts=corpus
        for set in tokens columns plain; do
          parser-compare --frames oracle/$set.frames --set "$set" --require-accepted --errors \
            --warnings oracle/$set.warnings scripts=corpus | sed "s/^/$set: /" | tee -a "$out/comparison"
          test "''${PIPESTATUS[0]}" = 0
        done
      '';
      # The parser against the oracle: the encoder reproduces every recorded
      # tree, every tree the parser returns equals Elixir's, the files listed
      # in tests/parser/matching-SET.txt keep matching, and those in
      # tests/parser/placed-SET.txt keep being rejected at Elixir's line and
      # column, and those in tests/parser/worded-SET.txt with Elixir's whole
      # error, its metadata, message and token. The parser warns as Elixir
      # does on every file, in the order Elixir emits its warnings
      # (crates/exnative-syntax/src/warnings.rs).
      parserComparison = pkgs.runCommand "exnative-parser-comparison" {
        nativeBuildInputs = [ parserSyntax ];
      } ''
        for set in tokens columns plain; do
          parser-compare --frames ${parserOracle}/$set.frames --set "$set" \
            --matching ${./tests/parser}/matching-$set.txt --require-accepted \
            --placed ${./tests/parser}/placed-$set.txt --errors \
            --worded ${./tests/parser}/worded-$set.txt \
            --warnings ${parserOracle}/$set.warnings \
            ${parserCorpusRoots} | sed "s/^/$set: /" | tee -a "$out"
          test "''${PIPESTATUS[0]}" = 0
        done
      '';
      # Alias resolution against pinned Elixir's compiler, which traces every
      # alias written in the code it compiles: our test programs compiled one
      # file at a time (their module and directive forms), and the generated
      # Phoenix application and its dependencies compiled by Mix.
      parserAliasOracle = pkgs.runCommand "exnative-parser-alias-oracle" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        mkdir -p "$out"
        cd "$TMPDIR"
        elixir ${./tests/parser/alias_oracle.exs} "$out/tests.txt" tests=${parserCorpusTests}
      '';
      parserAliasTrace = (beam.overrideScope (_: _: { inherit elixir; })).mixRelease {
        pname = "exnative-parser-alias-trace";
        version = "1.8.17";
        src = phoenixAcceptance.source;
        mixFodDeps = phoenixAcceptance.dependencies;
        env.ERL_FLAGS = "+S 2:2";
        env.ELIXIR_ERL_OPTIONS = "+fnu";
        dontMixDepsCompile = true;
        buildPhase = ''
          runHook preBuild
          ALIAS_TRACE_OUT="$PWD/aliases.txt" ALIAS_TRACE_ROOTS="phoenix=$MIX_DEPS_PATH app=$PWD" \
            elixir -r ${./tests/parser/alias_tracer.exs} -S mix do \
              deps.compile --no-deps-check --skip-umbrella-children + compile --no-deps-check
          runHook postBuild
        '';
        installPhase = ''
          install -Dm644 aliases.txt "$out/aliases.txt"
        '';
        dontFixup = true;
      };
      # Every traced reference the parser's alias resolution reports names the
      # traced module, and the files in tests/parser/matching-aliases-*.txt
      # keep matching.
      parserAliases = pkgs.runCommand "exnative-parser-aliases" {
        nativeBuildInputs = [ expanderTools ];
      } ''
        # Every compiled test file must match immediately. Keep the named
        # tests too, so a removed file or a skipped compilation still fails.
        awk -F '\t' '$1 == "compiled" { print $2 }' ${parserAliasOracle}/tests.txt > compiled.txt
        test -s compiled.txt
        # Reject accidental repetitions before merging named requirements
        # with traced files, where overlap between the two sets is normal.
        awk 'seen[$0]++ { print "duplicate alias fixture: " $0 > "/dev/stderr"; exit 1 }' \
          ${./tests/parser/matching-aliases-tests.txt}
        LC_ALL=C sort -u compiled.txt ${./tests/parser/matching-aliases-tests.txt} > required.txt
        alias-compare --no-assumptions --oracle ${parserAliasOracle}/tests.txt \
          --matching required.txt \
          tests=${parserCorpusTests} | sed "s/^/tests: /" | tee "$out"
        test "''${PIPESTATUS[0]}" = 0
        # Keep every traced coordinate but add an unavailable use on
        # the same line. The names still match by spelling. Only the
        # requirement for independent confirmation should reject them.
        mkdir -p control/m0
        awk -F '\t' '$2 == "tests/m0/independent-server.ex"' ${parserAliasOracle}/tests.txt > control.txt
        test -s control.txt
        sed 's/^  use GenServer$/  use GenServer; use :unknown_macro_provider/' \
          ${./tests/m0/independent-server.ex} > control/m0/independent-server.ex
        alias-compare --oracle control.txt tests=control > by-spelling
        status=0
        alias-compare --oracle control.txt --no-assumptions --list tests=control > strict 2>&1 || status=$?
        test "$status" = 1
        grep -q '^ASSUMED tests/m0/independent-server.ex:' strict
        grep -q 'unconfirmed alias resolution after use' strict
        alias-compare --oracle ${parserAliasTrace}/aliases.txt \
          --matching ${./tests/parser/matching-aliases-phoenix.txt} \
          app=${phoenixAcceptance.source} \
          phoenix=${phoenixAcceptance.dependencies} | sed "s/^/phoenix: /" | tee -a "$out"
        test "''${PIPESTATUS[0]}" = 0
      '';
      # The current frontend's expanded programs, for the alias fact join:
      # each program's file table and its remote calls and structs, by site
      # (tests/parser/alias-join-frames.sh). It depends on the frontend and the
      # programs, not on the parser, so a parser change reuses it.
      parserAliasJoinPrograms = pkgs.lib.fileset.toSource {
        root = ./tests;
        fileset = pkgs.lib.fileset.unions [ ./tests/m2 ./tests/m5 ./tests/stdlib ];
      };
      parserAliasJoinFrames = pkgs.runCommand "exnative-parser-alias-join-frames" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.jq ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        jobs=''${NIX_BUILD_CORES:-1}
        if test "$jobs" -lt 1; then jobs=$(nproc); fi
        bash ${./tests/parser/alias-join-frames.sh} ${compiledFrontend} ${parserAliasJoinPrograms} "$out" "$jobs"
      '';
      # The whole-program alias fact table joined with those programs by site
      # (crates/exnative-syntax/src/aliases/join.rs): every remote call and
      # struct a fact meets names the fact's module, is one of Elixir's
      # rewrites (read from elixir_rewrite.erl) or of the frontend's own
      # lowerings (each named here, and each must be used), or is a call a
      # macro generated at the site of a confirmed one; every file of every
      # program parses; and the counts stay at or above
      # tests/parser/alias-join.txt. The one lowering: nested Map.update!/3
      # calls fused into exnative_bif.map_update_path/4 (frontend/map_paths.exs).
      parserAliasJoin = pkgs.runCommand "exnative-parser-alias-join" {
        nativeBuildInputs = [ parserSyntax ];
      } ''
        mkdir root
        ln -s ${./frontend} root/frontend
        programs=()
        while IFS= read -r program; do
          programs+=("${parserAliasJoinFrames}/''${program//\//_}")
        done < ${parserAliasJoinFrames}/programs.txt
        alias-join --rewrites ${elixir.src}/lib/elixir/src/elixir_rewrite.erl \
          --lowering Elixir.Map,exnative_bif,map_update_path,4 \
          --root "$PWD/root" --root ${elixir.src}/lib/elixir \
          --at-least ${./tests/parser/alias-join.txt} "''${programs[@]}" | tee "$out"
        test "''${PIPESTATUS[0]}" = 0
      '';
      # The parser's NFC, which it applies to words as Elixir's tokenizer
      # does, against pinned OTP's unicode:characters_to_nfc_list/1: the
      # decomposition table regenerated from OTP's Unicode data must equal
      # the committed one, and the parser must agree with OTP on every vector
      # the generator writes. Likewise the tables that decide where Elixir
      # places an identifier that mixes scripts (OTP's NFKC, Elixir's
      # confusables and directions), and the parser's NFKC, confusable
      # skeleton and placement against OTP's and Elixir's own results.
      parserNormalization = pkgs.runCommand "exnative-parser-normalization" {
        nativeBuildInputs = [ elixir beam.erlang parserSyntax ];
        LANG = "C.UTF-8";
      } ''
        elixir ${./tests/parser/nfc_tables.exs} ${beam.erlang.src}/lib/stdlib/uc_spec \
          nfc_tables.rs vectors.txt
        if ! cmp -s nfc_tables.rs ${./crates/exnative-syntax/src/lexer/nfc_tables.rs}; then
          diff -u ${./crates/exnative-syntax/src/lexer/nfc_tables.rs} nfc_tables.rs >&2 || true
          echo "parser normalization: the decomposition table differs from pinned OTP's Unicode data" >&2
          exit 1
        fi
        elixir ${./tests/parser/suggestion_tables.exs} ${elixir.src}/lib/elixir/unicode \
          ${beam.erlang.src}/lib/stdlib/uc_spec suggestion_tables.rs suggestions.txt
        if ! cmp -s suggestion_tables.rs ${./crates/exnative-syntax/src/lexer/suggestion_tables.rs}; then
          diff -u ${./crates/exnative-syntax/src/lexer/suggestion_tables.rs} suggestion_tables.rs >&2 || true
          echo "parser normalization: the suggestion tables differ from pinned OTP's and Elixir's Unicode data" >&2
          exit 1
        fi
        nfc-check vectors.txt suggestions.txt | tee "$out"
        test "''${PIPESTATUS[0]}" = 0
      '';
      # The Erlang term text yecc gives the token pinned Elixir's parser stops
      # before, which its "syntax error before: " errors carry, against
      # pinned OTP's io_lib:format("~tp", ...): every token pinned Elixir's
      # tokenizer produces for the parser corpus, whole and as its value,
      # and terms at the edges of the layout. Terms holding floats are
      # counted and skipped until the parser writes floats.
      parserTokenText = pkgs.runCommand "exnative-parser-token-text" {
        nativeBuildInputs = [ elixir beam.erlang parserSyntax pkgs.luajit ];
        LANG = "C.UTF-8";
      } ''
        # The float writer's Ryu tables are pinned OTP's, as generated.
        luajit ${./crates/exnative-syntax/tools/gen-ryu-tables.lua} \
          ${beam.erlang.src}/erts/emulator/ryu ryu-table.rs
        if ! cmp -s ryu-table.rs ${./crates/exnative-syntax/src/lalr/erl_print/float/table.rs}; then
          diff -u ${./crates/exnative-syntax/src/lalr/erl_print/float/table.rs} ryu-table.rs | head -20 >&2 || true
          echo "parser token text: float/table.rs differs from what gen-ryu-tables.lua writes for pinned OTP" >&2
          exit 1
        fi
        elixir ${./tests/parser/token_text.exs} vectors.bin \
          ${parserCorpusRoots}
        token-text-check vectors.bin | tee "$out"
        test "''${PIPESTATUS[0]}" = 0
      '';
      # Mutated copies of our test programs and the Phoenix corpus (a line
      # deleted, duplicated, swapped, joined or split, or a character deleted,
      # duplicated, swapped or inserted, for fixed seeds) recorded by pinned
      # Elixir's parser: inputs the corpus as written never shows, many of
      # them errors.
      parserMutationOracle = pkgs.runCommand "exnative-parser-mutation-oracle" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        for kind in lines chars; do
          for seed in 1 2 3 4 5 6 7 8 9 10; do
            elixir ${./tests/parser/mutate.exs} "$kind" "$seed" 2 "$out/$kind$seed/src" \
              tests=${parserCorpusTests} phoenix=${phoenixAcceptance.dependencies}
            elixir ${./tests/parser/oracle.exs} "$out/$kind$seed/oracle" \
              mutated="$out/$kind$seed/src"
          done
        done
      '';
      # The parser on every mutated file, in each option set: a tree other
      # than Elixir's, a tree where Elixir reports an error, or a file Elixir
      # parses that the parser reports as unsupported fails, and so do
      # warnings other than Elixir's. For each option set, require the
      # entire error term for every file the oracle rejects.
      parserMutations = pkgs.runCommand "exnative-parser-mutations" {
        nativeBuildInputs = [ parserSyntax ];
      } ''
        for kind in lines chars; do for seed in 1 2 3 4 5 6 7 8 9 10; do run=$kind$seed
          for set in tokens columns plain; do
            errors=${parserMutationOracle}/$run/oracle/$set.errors
            test -s "$errors"
            parser-compare --frames ${parserMutationOracle}/$run/oracle/$set.frames \
              --worded "$errors" \
              --warnings ${parserMutationOracle}/$run/oracle/$set.warnings \
              --set "$set" --require-accepted mutated=${parserMutationOracle}/$run/src \
              | sed "s/^/$run $set: /" | tee -a "$out"
            test "''${PIPESTATUS[0]}" = 0
          done
        done; done
      '';
      # The vocabulary of the parser's enumeration (tests/parser/enumerate.exs):
      # every operator pinned Elixir's tokenizer reads (found by tokenizing
      # every string of up to four punctuation characters), every reserved
      # word (found by tokenizing every word of its sources) and literal forms,
      # beside the core vocabulary of 57 tokens. It fails unless the inputs the
      # check builds from the full vocabulary produce every terminal of
      # elixir_parser.yrl the oracle's options can reach, every operator and
      # every reserved word, and, as a control, unless the core vocabulary
      # alone leaves some out.
      parserVocabulary = pkgs.runCommand "exnative-parser-vocabulary" {
        nativeBuildInputs = [ elixir beam.erlang ];
        LANG = "C.UTF-8";
      } ''
        mkdir -p "$out"
        elixir ${./tests/parser/enumerate.exs} vocabulary ${elixir.src}/lib/elixir/src \
          "$out/vocabulary.etf" > "$out/report"
        cat "$out/report"
      '';
      # The enumeration's runs, each a name and the generator's arguments:
      # every sequence of two and of three tokens from the core vocabulary,
      # joined by a space, by nothing and by a newline; 200,000 sequences each
      # of four, five and six core tokens drawn from a fixed seed with a joiner
      # chosen at each gap; every sequence of two tokens from the full
      # vocabulary with each joiner; every pair of operators (grid); every
      # operator and reserved word as a name (spellings); 200,000 sequences of
      # three tokens from the full vocabulary; and every sequence of three
      # tokens from the full vocabulary with each joiner (6,899,904). Each run
      # is one bundle file rather than a file per input.
      parserEnumerationRuns = [
        "2space sequences core 2 space" "2none sequences core 2 none" "2newline sequences core 2 newline"
        "3space sequences core 3 space" "3none sequences core 3 none" "3newline sequences core 3 newline"
        "4-sampled sequences core 4 mixed 200000 1" "5-sampled sequences core 5 mixed 200000 1"
        "6-sampled sequences core 6 mixed 200000 1"
        "full2space sequences full 2 space" "full2none sequences full 2 none"
        "full2newline sequences full 2 newline"
        "grid grid" "spellings spellings"
        "full3-sampled sequences full 3 mixed 200000 1"
        "full3space sequences full 3 space" "full3none sequences full 3 none"
        "full3newline sequences full 3 newline"
      ];
      # Writes run "$1" (mode "$2", its arguments after) to the bundle
      # $TMPDIR/$1.bundle.
      parserEnumerationGenerate = ''
        generate() {
          local run=$1 mode=$2
          shift 2
          case $mode in
            sequences)
              local name=$1
              shift
              elixir ${./tests/parser/enumerate.exs} sequences ${parserVocabulary}/vocabulary.etf \
                "$name" "$TMPDIR/$run.bundle" "$@" ;;
            *) elixir ${./tests/parser/enumerate.exs} "$mode" ${parserVocabulary}/vocabulary.etf "$TMPDIR/$run.bundle" ;;
          esac
        }
        runs=( ${pkgs.lib.concatMapStringsSep " " pkgs.lib.escapeShellArg parserEnumerationRuns} )
      '';
      # Every enumeration run as pinned Elixir's parser records it. Only the
      # recordings are kept; parserEnumeration writes the inputs again, as
      # they depend only on the generator's arguments.
      parserEnumerationOracle = pkgs.runCommand "exnative-parser-enumeration-oracle" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        ${parserEnumerationGenerate}
        for spec in "''${runs[@]}"; do
          read -r -a args <<< "$spec"
          run=''${args[0]}
          generate "''${args[@]}"
          elixir ${./tests/parser/oracle.exs} "$out/$run" enum="$TMPDIR/$run.bundle"
          rm -f "$TMPDIR/$run.bundle"
        done
      '';
      # Three runs of 100,000 inputs drawn from Elixir's grammar
      # (tests/parser/derive.exs, seeds 1 to 3), most of which Elixir
      # accepts, where it rejects most enumerated inputs: each a name, a
      # count and a seed. They are recorded apart from the enumeration, whose
      # recordings stay as they are.
      parserDerivedRuns = [ "derived1 100000 1" "derived2 100000 2" "derived3 100000 3" ];
      # Writes derived run "$1" ("$2" inputs from seed "$3") to the bundle
      # $TMPDIR/$1.bundle.
      parserDerivedGenerate = ''
        derive() {
          elixir ${./tests/parser/derive.exs} ${elixir.src}/lib/elixir/src/elixir_parser.yrl \
            ${parserVocabulary}/vocabulary.etf "$TMPDIR/$1.bundle" "$2" "$3"
        }
        derived=( ${pkgs.lib.concatMapStringsSep " " pkgs.lib.escapeShellArg parserDerivedRuns} )
      '';
      parserDerivedOracle = pkgs.runCommand "exnative-parser-derived-oracle" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        ${parserDerivedGenerate}
        for spec in "''${derived[@]}"; do
          read -r -a args <<< "$spec"
          run=''${args[0]}
          derive "''${args[@]}"
          elixir ${./tests/parser/oracle.exs} "$out/$run" enum="$TMPDIR/$run.bundle"
          rm -f "$TMPDIR/$run.bundle"
        done
      '';
      # The character runs (tests/parser/characters.lua): every input of one,
      # two and three characters of printable ASCII, tab, newline and
      # carriage return (one character also after a few prefixes), and
      # 100,000 strings of four to six of them drawn from seed 1, each
      # ending where its characters end and with a newline after them, which
      # the enumeration, ending every input with a newline after whole
      # tokens, leaves out: each a name and, for the drawn run, a count and
      # a seed. They are recorded apart from the enumeration.
      parserCharacterRuns = [ "chars1" "chars2" "chars3" "chars-sampled 100000 1" ];
      # Writes character run "$1" (its count and seed after, if drawn) to
      # the bundle $TMPDIR/$1.bundle.
      parserCharacterGenerate = ''
        characters() {
          luajit ${./tests/parser/characters.lua} "$1" "$TMPDIR/$1.bundle" "''${@:2}"
        }
        characterRuns=( ${pkgs.lib.concatMapStringsSep " " pkgs.lib.escapeShellArg parserCharacterRuns} )
      '';
      parserCharacterOracle = pkgs.runCommand "exnative-parser-character-oracle" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.luajit ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        ${parserCharacterGenerate}
        for spec in "''${characterRuns[@]}"; do
          read -r -a args <<< "$spec"
          run=''${args[0]}
          characters "''${args[@]}"
          elixir ${./tests/parser/oracle.exs} "$out/$run" enum="$TMPDIR/$run.bundle"
          rm -f "$TMPDIR/$run.bundle"
        done
      '';
      # The parser on every enumerated, derived and character input, in both
      # option sets: a tree other than Elixir's, a tree where Elixir reports an
      # error, a file Elixir parses that the parser reports as unsupported, or
      # a crash fails, and so do fewer inputs rejected at Elixir's line and
      # column than tests/parser/enumeration-placed.txt records for the run,
      # fewer rejected with Elixir's whole error, its metadata, message and
      # token, than tests/parser/enumeration-worded.txt records, and fewer
      # inputs Elixir accepts, the only ones whose trees are compared, than
      # tests/parser/enumeration-accepted.txt records, and so do warnings
      # other than Elixir's. Each file must name every run in each of the
      # three option sets and nothing else.
      parserEnumeration = pkgs.runCommand "exnative-parser-enumeration" {
        nativeBuildInputs = [ parserSyntax elixir beam.erlang pkgs.luajit ];
        LANG = "C.UTF-8";
      } ''
        ${parserEnumerationGenerate}
        ${parserDerivedGenerate}
        ${parserCharacterGenerate}
        floors=${./tests/parser/enumeration-placed.txt}
        accepted=${./tests/parser/enumeration-accepted.txt}
        worded=${./tests/parser/enumeration-worded.txt}
        for file in "$floors" "$accepted" "$worded"; do
          if test "$(grep -c . "$file")" != "$((3 * (''${#runs[@]} + ''${#derived[@]} + ''${#characterRuns[@]})))"; then
            echo "parser enumeration: $file must hold one floor per run and option set" >&2
            exit 1
          fi
        done
        # Compares run "$1", recorded in "$2", in each option set.
        compare() {
          local run=$1 oracle=$2 set floor least words
          for set in tokens columns plain; do
            floor=$(awk -v run="$run" -v set="$set" '$1 == run && $2 == set { print $3 }' "$floors")
            least=$(awk -v run="$run" -v set="$set" '$1 == run && $2 == set { print $3 }' "$accepted")
            words=$(awk -v run="$run" -v set="$set" '$1 == run && $2 == set { print $3 }' "$worded")
            if test -z "$floor" || test -z "$least" || test -z "$words"; then
              echo "parser enumeration: no floor for $run $set in $floors, $accepted or $worded" >&2
              exit 1
            fi
            parser-compare --frames "$oracle/$run/$set.frames" \
              --set "$set" --require-accepted --errors --placed-at-least "$floor" \
              --worded-at-least "$words" \
              --warnings "$oracle/$run/$set.warnings" \
              --accepted-at-least "$least" enum="$TMPDIR/$run.bundle" \
              | sed "s/^/$run $set: /" | tee -a "$out"
            test "''${PIPESTATUS[0]}" = 0
          done
          rm -f "$TMPDIR/$run.bundle"
        }
        for spec in "''${runs[@]}"; do
          read -r -a args <<< "$spec"
          generate "''${args[@]}"
          compare "''${args[0]}" ${parserEnumerationOracle}
        done
        for spec in "''${derived[@]}"; do
          read -r -a args <<< "$spec"
          derive "''${args[@]}"
          compare "''${args[0]}" ${parserDerivedOracle}
        done
        for spec in "''${characterRuns[@]}"; do
          read -r -a args <<< "$spec"
          characters "''${args[@]}"
          compare "''${args[0]}" ${parserCharacterOracle}
        done
      '';
      # Every production of Elixir's grammar is reached by an input Elixir
      # accepts, in the corpus or the derived runs, except those
      # tests/parser/rejected-productions.txt lists, whose actions report an
      # error, and those tests/parser/unreached-productions.txt lists with
      # the reason no input can reach them. parser-reductions counts the
      # rules the parser reduces by on each input, and fails on an
      # unreached production neither list names, on an error production no
      # rejected input reaches with Elixir's whole error, and on a listed
      # production an input reaches otherwise than its list says, so a
      # production no test exercises is found when the grammar or the
      # inputs change.
      parserReductions = pkgs.runCommand "exnative-parser-reductions" {
        nativeBuildInputs = [ parserSyntax elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        ${parserDerivedGenerate}
        recordings=( --frames ${parserOracle}/plain.frames ${parserCorpusRoots} )
        for spec in "''${derived[@]}"; do
          read -r -a args <<< "$spec"
          derive "''${args[@]}"
          recordings+=( --frames "${parserDerivedOracle}/''${args[0]}/plain.frames" enum="$TMPDIR/''${args[0]}.bundle" )
        done
        parser-reductions --unreached ${./tests/parser/unreached-productions.txt} \
          --rejected-only ${./tests/parser/rejected-productions.txt} \
          "''${recordings[@]}" > "$out"
      '';
      # Every executable line of pinned Elixir's tokenizer runs for some
      # input of the corpus or the derived runs, in the oracle's option
      # sets, except those tests/parser/tokenizer-unrun.txt names with the
      # reason none can. The oracle records the inputs under :cover
      # (tests/parser/oracle_cover.exs), and tests/parser/tokenizer-unrun.lua
      # fails on an unrun line the list does not name and on a named line
      # that runs, so that tokenizer code no comparison reaches is found
      # when the corpus or Elixir changes.
      parserTokenizerCoverage = pkgs.runCommand "exnative-parser-tokenizer-coverage" {
        nativeBuildInputs = [ elixir beam.erlang pkgs.luajit ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        ${parserDerivedGenerate}
        corpora=( ${parserCorpusRoots} )
        for spec in "''${derived[@]}"; do
          read -r -a args <<< "$spec"
          derive "''${args[@]}"
          corpora+=( "''${args[0]}=$TMPDIR/''${args[0]}.bundle" )
        done
        elixir ${./tests/parser/oracle_cover.exs} "$TMPDIR/lines.tsv" ${./tests/parser/oracle.exs} \
          "$TMPDIR/oracle" "''${corpora[@]}"
        luajit ${./tests/parser/tokenizer-unrun.lua} "$TMPDIR/lines.tsv" \
          ${./tests/parser/tokenizer-unrun.txt} ${elixir.src}/lib/elixir/src > "$out"
      '';
      # The macro expander's oracle (docs/plan_context/native-expander.md,
      # stage 1): for every module the test programs define, every module of
      # ExNative's own standard library and every module of Elixir the
      # fixture Mix projects and the Phoenix acceptance application build,
      # their dependencies' included, the debug
      # info Elixir writes as the packaged frontend compiles it,
      # which holds the module's definitions as Elixir expanded them
      # (tests/expander/oracle.exs and record.sh). The frontend runs without
      # the compiler and so parses with Elixir's parser: the recordings
      # depend on the frontend and the sources, not on ExNative's parser.
      # The standalone milestone programs, library fixtures, and the
      # expander's own cases and rejections. m0 and m1 also hold test runners
      # written as scripts. Exclude only those runners.
      expanderPrograms = pkgs.lib.fileset.toSource {
        root = ./tests;
        # record.sh discovers only .ex and .exs programs. Exclude the
        # two runners without making unrelated shell or Rust changes
        # rebuild every standalone reference and every Mix project.
        fileset = with pkgs.lib.fileset; difference
          (unions (map parserCorpusFiles ([
            ./tests/stdlib ./tests/expander/cases ./tests/expander/rejects
          ] ++ map (n: ./tests + "/m${toString n}") (pkgs.lib.range 0 10))))
          (unions [ ./tests/m0/frontend-test.exs ./tests/m1/frontend-work.exs ]);
      };
      # A fixture edit should not invalidate the two Mix builds per
      # project. Keep the second, moved recording below independent so
      # that it checks both the partition and every recorded byte.
      expanderReferenceInputs = {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      };
      expanderMixInputs = expanderReferenceInputs // {
        nativeBuildInputs = expanderReferenceInputs.nativeBuildInputs ++ [ phoenixAcceptance.hex beam.rebar3 ];
        HEX_OFFLINE = "1";
        MIX_REBAR3 = "${beam.rebar3}/bin/rebar3";
      };
      expanderJobs = ''
        jobs=''${NIX_BUILD_CORES:-1}
        if test "$jobs" -lt 1; then jobs=$(nproc); fi
      '';
      expanderProgramRecordings = pkgs.runCommand "exnative-expander-programs" expanderReferenceInputs ''
        ${expanderJobs}
        bash ${./tests/expander/record.sh} ${./tests/expander/oracle.exs} ${compiledFrontend} \
          ${expanderPrograms} "$out" "$jobs"
      '';
      expanderProjectRecordings = pkgs.runCommand "exnative-expander-projects" expanderMixInputs ''
        ${expanderJobs}
        ${schedulerProjects}
        ${schedulerPhoenix}
        bash ${./tests/expander/record.sh} ${./tests/expander/oracle.exs} ${compiledFrontend} \
          - "$out" "$jobs" "''${projects[@]}"
      '';
      expanderRecordings = pkgs.runCommand "exnative-expander-recordings" {} ''
        mkdir "$out"
        cp -r ${expanderProgramRecordings}/. "$out/"
        cp -r ${expanderProjectRecordings}/projects "$out/"
      '';
      # The oracle recorded again, from a copy of the programs elsewhere and
      # each project's own new copy, must be the first recording byte for
      # byte, so that it depends neither on the run nor on where the
      # programs are, as a comparison needs; each recording already fails
      # when it holds the path of the frontend, of what it compiles or of its
      # working directory. Projects build at the same path in both
      # (record.sh), since Phoenix's templates record a hash of theirs.
      # Controls first show that the recordings' one canonical order, of
      # clauses that run the same in any order, reorders no others.
      expanderOracle = pkgs.runCommand "exnative-expander-oracle" expanderMixInputs ''
        ${expanderJobs}
        ${schedulerProjects}
        ${schedulerPhoenix}
        elixir ${./tests/expander/canonical-controls.exs} ${./tests/expander/oracle.exs}
        mkdir "$TMPDIR/moved"
        cp -R --no-preserve=mode ${expanderPrograms} "$TMPDIR/moved/tests"
        bash ${./tests/expander/record.sh} ${./tests/expander/oracle.exs} ${compiledFrontend} \
          "$TMPDIR/moved/tests" "$TMPDIR/again" "$jobs" "''${projects[@]}"
        diff -r ${expanderRecordings} "$TMPDIR/again"
        elixir ${./tests/expander/oracle.exs} summary ${expanderRecordings} | tee "$out"
      '';
      # ExNative's expander against the oracle (crates/exnative-expander-tools):
      # each module it expands is the payload Elixir recorded, the modules
      # that match are exactly those tests/expander/matching.txt lists, and
      # its tables are pinned Elixir's and OTP's: Kernel's functions and
      # macros, Application's macros and the special forms, as __info__/1
      # gives them (tests/expander/kernel-info.exs), the inline and rewrite
      # rules of elixir_rewrite.erl, the guard functions and operators of
      # erl_internal.erl, and the fields and defaults of Elixir's structs,
      # crates/exnative-expander/src/structs_table.rs, which must be what
      # tests/expander/structs.exs prints, and the functions and macros of
      # Elixir's modules, crates/exnative-expander/src/modules_table.rs,
      # which must be what tests/expander/modules.exs prints. The programs
      # Elixir rejects
      # (tests/expander/rejects) it must reject with Elixir's errors, those
      # tests/expander/rejecting.txt lists, and every reason its source can
      # reject for needs a case or a line of
      # tests/expander/uncovered-reasons.txt. Every error and warning
      # pinned Elixir's expansion words is one it gives or has a line of
      # tests/expander/unbuilt-diagnostics.txt. A message it words must be
      # Elixir's, word for word, and the cases whose every message it words
      # are exactly those tests/expander/worded.txt lists. The warnings of
      # each program whose modules all match, and of each it rejects as
      # Elixir does, are those Elixir's expansion emitted, where the
      # expander emits their reason, and the programs it
      # warns for as Elixir does are exactly those tests/expander/warned.txt
      # lists. ExNative's own standard library (frontend/stdlib) expands from
      # its files as the oracle recorded it, every file with a recording.
      expanderComparison = pkgs.runCommand "exnative-expander-comparison" {
        nativeBuildInputs = [ expanderTools elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        elixir ${./tests/expander/kernel-info.exs} > kernel-info.txt
        elixir ${./tests/expander/structs.exs} > structs_table.rs
        if ! cmp -s structs_table.rs ${./crates/exnative-expander/src/structs_table.rs}; then
          diff -u ${./crates/exnative-expander/src/structs_table.rs} structs_table.rs >&2 || true
          echo "expander comparison: crates/exnative-expander/src/structs_table.rs is not what tests/expander/structs.exs prints" >&2
          exit 1
        fi
        elixir ${./tests/expander/modules.exs} > modules_table.rs
        elixir ${./tests/expander/release-modules.exs} > release-modules.tsv
        diff -u ${./crates/exnative-cli/src/analysis/release-modules.tsv} release-modules.tsv
        elixir ${./tests/expander/release-resources.exs} > release-resources.tsv
        diff -u ${./crates/exnative-cli/src/direct/project/release-resources.tsv} release-resources.tsv
        elixir -r ${./tests/m0/runtime-tools.ex} -e '
          Logger.configure(level: :error)
          :ok = :application.load({:application, :tools,
            [vsn: ~c"0.1.0", applications: [:kernel, :stdlib, :elixir, :runtime_tools]]})
          :ok = Application.load(:runtime_tools)
          Tools.main()
          Tools.metadata()
          :ok = :application.load({:application, :support, [vsn: ~c"0.1.0"]})
          :ok = :application.load({:application, :resources,
            [vsn: ~c"0.1.0", applications: [:kernel, :stdlib, :elixir, :public_key, :eex, :xmerl, :unused_optional, :support],
             optional_applications: [:xmerl, :unused_optional]]})
          :ok = Application.put_env(:resources, :opts, format: "f", metadata: [:request_id])
          for app <- [:public_key, :asn1, :crypto, :eex, :xmerl], do: :ok = Application.load(app)
          Tools.resources()
        ' > runtime-tools.out
        printf '%s\n' '[:runtime_tools, :tools]' stopped \
          'day=2026-01-01 time_of_day=12:34:56.123 local=2026-02-03 04:05:06 utc=2026-03-04 05:06:07Z done' \
          '[:asn1, :crypto, :public_key, :eex, :xmerl, :support, :resources]' > runtime-tools.expected
        diff -u runtime-tools.expected runtime-tools.out
        if ! cmp -s modules_table.rs ${./crates/exnative-expander/src/modules_table.rs}; then
          diff -u ${./crates/exnative-expander/src/modules_table.rs} modules_table.rs >&2 || true
          echo "expander comparison: crates/exnative-expander/src/modules_table.rs is not what tests/expander/modules.exs prints" >&2
          exit 1
        fi
        ${schedulerProjects}
        projectArgs=()
        for project in "''${projects[@]}"; do projectArgs+=( --project "$project" ); done
        elixir_ebin=$(elixir -e 'IO.write(Path.expand(:code.lib_dir(:elixir, :ebin)))')
        test -d "$elixir_ebin"
        expander-compare --elixir-ebin "$elixir_ebin" --recordings ${expanderRecordings} --tests ${expanderPrograms} \
          "''${projectArgs[@]}" \
          --matching ${./tests/expander/matching.txt} --kernel-info kernel-info.txt \
          --rewrite-source ${elixir.src}/lib/elixir/src/elixir_rewrite.erl \
          --erl-internal ${beam.erlang.src}/lib/stdlib/src/erl_internal.erl \
          --rejecting ${./tests/expander/rejecting.txt} \
          --expander-source ${./crates/exnative-expander/src} \
          --uncovered ${./tests/expander/uncovered-reasons.txt} \
          --elixir-source ${elixir.src} \
          --unbuilt ${./tests/expander/unbuilt-diagnostics.txt} \
          --worded ${./tests/expander/worded.txt} \
          --warned ${./tests/expander/warned.txt} \
          --require-source frontend/kernel_conditionals.exs=${./frontend/kernel_conditionals.exs} \
          --stdlib-source ${./frontend/stdlib} | tee "$out"
        test "''${PIPESTATUS[0]}" = 0
      '';
      # The evaluator's oracle (docs/plan_context/native-evaluator.md): what
      # each module's run/0 in tests/evaluator/cases returns or raises under
      # pinned Elixir, recorded by tests/evaluator/oracle.exs. Recorded
      # twice, it must be the same byte for byte, so that a comparison
      # depends on the code alone.
      evaluatorRecordings = pkgs.runCommand "exnative-evaluator-recordings" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        export HOME="$TMPDIR"
        elixir ${./tests/evaluator/oracle.exs} ${./tests/evaluator/cases} "$out"
        elixir ${./tests/evaluator/oracle.exs} ${./tests/evaluator/cases} "$TMPDIR/again"
        diff -r "$out" "$TMPDIR/again"
      '';
      # ExNative's compile-time evaluator against its oracle
      # (crates/exnative-expander-tools): each case parsed, expanded and
      # loaded by ExNative's own parser, expander and evaluator, each
      # module's run/0 must return or raise what Elixir's did, and the
      # modules that do are exactly those tests/evaluator/evaluated.txt
      # lists.
      evaluatorComparison = pkgs.runCommand "exnative-evaluator-comparison" {
        nativeBuildInputs = [ expanderTools ];
        LANG = "C.UTF-8";
      } ''
        evaluator-compare --recordings ${evaluatorRecordings} --cases ${./tests/evaluator/cases} \
          --evaluated ${./tests/evaluator/evaluated.txt} | tee "$out"
        test "''${PIPESTATUS[0]}" = 0
      '';
      upstreamDirect = pkgs.runCommand "exnative-upstream-direct" {
        nativeBuildInputs = [ parserSyntax ];
      } ''
        upstream-extract ${elixir.src}/lib/elixir/test/elixir ${upstreamSources} "$out" \
          bitwise range regex list string kernel/sigils kernel/comprehension kernel/with kernel inspect integer keyword map
      '';

      upstreamFixtures = pkgs.runCommand "exnative-upstream-fixtures" {
        nativeBuildInputs = [ elixir beam.erlang ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        elixir ${upstreamExtractor}/extract.exs ${elixir.src}/lib/elixir/test/elixir "$out"
      '';
      # Checked-in programs and oracle-generated fixtures have separate inputs.
      # Keep all checked-in programs visible to the derivation audit.
      upstreamSourceApps = let
        source = fixture: dependencies: entry:
          applicationWith ./tests/upstream fixture entry dependencies;
      in builtins.mapAttrs (entry: build: build entry) {
        "NativeAtomBinary.inspect_dynamic/0" = source "atom-binary" {};
        "NativeAtomBinary.main/0" = source "atom-binary" {};
        "NativeAtomBinary.raw_catch/0" = source "atom-binary" {};
        "NativeBuiltinSigils.atom_words/0" = source "sigils" {};
        "NativeBuiltinSigils.main/0" = source "sigils" { pcre2 = regexPcre2.out; };
        "NativeCaptureInspection.main/0" = source "inspect-captures" {};
        "NativeDefaultFlatMaps.main/0" = source "inspect-default-flat-maps" {};
        "NativeFlatInspection.main/0" = source "inspect-algebra-flat" {};
        "NativeGraphemeRange.main/0" = source "grapheme-range" { cargoVendor = bigintGraphemeVendor; };
        "NativeGroupedInspect.main/0" = source "inspect-algebra-group" {};
        "NativeInspectColors.main/0" = source "inspect-colors" { pcre2 = regexPcre2.out; };
        "NativeInspectIsoDate.main/0" = source "inspect-iso-date" { cargoVendor = bigintVendor; };
        "NativeInspectIsoDate.small/0" = source "inspect-iso-date" {};
        "NativeInspectIsoNaiveDateTime.main/0" = source "inspect-iso-naive-datetime" { cargoVendor = bigintVendor; };
        "NativeInspectIsoNaiveDateTime.small/0" = source "inspect-iso-naive-datetime" {};
        "NativeInspectIsoOffsetDateTime.main/0" = source "inspect-iso-offset-datetime" { cargoVendor = bigintVendor; };
        "NativeInspectIsoOffsetDateTime.small/0" = source "inspect-iso-offset-datetime" {};
        "NativeInspectIsoTime.big/0" = source "inspect-iso-time" { cargoVendor = bigintVendor; };
        "NativeInspectIsoTime.main/0" = source "inspect-iso-time" {};
        "NativeInspectIsoUtcDateTime.main/0" = source "inspect-iso-utc-datetime" { cargoVendor = bigintVendor; };
        "NativeInspectIsoUtcDateTime.small/0" = source "inspect-iso-utc-datetime" {};
        "NativeInspectOptions.main/0" = source "inspect-options" {};
        "NativeInspectRange.main/0" = source "inspect-styles" { cargoVendor = bigintVendor; };
        "NativeInspectSortedFloatMaps.main/0" = source "inspect-sorted-float-maps" { ryu = floatShort; };
        "NativeInspectStyles.main/0" = source "inspect-styles" { cargoVendor = bigintVendor; };
        "NativeInspectVersion.main/0" = source "inspect-version" { cargoVendor = bigintVendor; };
        "NativeInspectWidth.main/0" = source "inspect-width" {};
        "NativeIntegerPrefix.default_small/0" = source "floor-div" {};
        "NativeIntegerPrefix.main/0" = source "floor-div" { cargoVendor = bigintVendor; ryu = floatShort; };
        "NativeListEffects.improper/0" = source "list-effects" {};
        "NativeListEffects.main/0" = source "list-effects" {};
        "NativeListEffects.variable_improper/0" = source "list-effects" { cargoVendor = bigintVendor; ryu = floatShort; };
        "NativeListEffects.wrap/0" = source "list-effects" {};
        "NativeMapGet.main/0" = source "map-get" {};
        "NativeMapInspect.main/0" = source "inspect-scalars" { cargoVendor = bigintVendor; };
        "NativeMapKeyGuard.main/0" = source "map-key-guard" {};
        "NativeMapKeyGuard.new_map/0" = source "map-key-guard" {};
        "NativeMapLibrary.main/0" = source "map-library" {};
        "NativeMapUpdateError.main/0" = source "map-error" {};
        "NativeNestInspect.main/0" = source "inspect-algebra-nest" {};
        "NativeNestedInspection.main/0" = source "inspect-nested-protocol" {};
        "NativeNestedInspection.option_sensitive/0" = source "inspect-nested-protocol" {};
        "NativeOptionInspection.main/0" = source "inspect-protocol-options" {};
        "NativeOptionalIntegerText.main/0" = source "stdio" { cargoVendor = bigintVendor; };
        "NativeRegexEffects.escape_only/0" = source "regex-effects" {};
        "NativeRegexEffects.inspection/0" = source "regex-effects" { pcre2 = regexPcre2.out; };
        "NativeRegexEffects.inspection_metadata/0" = source "regex-effects" {};
        "NativeRegexEffects.main/0" = source "regex-effects" { pcre2 = regexPcre2.out; };
        "NativeRegexEffects.names_only/0" = source "regex-effects" { pcre2 = regexPcre2.out; };
        "NativeScalarInspect.main/0" = source "inspect-scalars" { cargoVendor = bigintVendor; ryu = floatShort; };
        "NativeSortedMapKeys.main/0" = source "inspect-sorted-keys" { cargoVendor = bigintVendor; };
        "NativeStdioPuts.invalid/0" = source "stdio" {};
        "NativeStdioPuts.main/0" = source "stdio" { cargoVendor = bigintVendor; ryu = floatShort; };
        "NativeStringCase.ascii/0" = source "string-case" {};
        "NativeStringCase.main/0" = source "string-case" {};
        "NativeStringMatch.borrowed/0" = source "grapheme-range" {};
        "NativeStringMatch.main/0" = source "grapheme-range" {};
        "NativeStructInspect.custom/0" = source "inspect-scalars" {};
        "NativeStructInspect.main/0" = source "inspect-scalars" {};
        "NativeStructuredInspect.main/0" = source "inspect-scalars" { cargoVendor = bigintVendor; ryu = floatShort; };
        "NativeUpstreamFloorDiv.main/0" = source "floor-div" { cargoVendor = bigintVendor; };
        "NativeUtf8Traversal.codepoints/0" = source "grapheme-range" {};
        "NativeUtf8Traversal.reverse/0" = source "grapheme-range" { cargoVendor = graphemeVendor; };
      };
      upstreamCodepoints = upstreamSourceApps."NativeUtf8Traversal.codepoints/0";
      upstreamAsciiCase = upstreamSourceApps."NativeStringCase.ascii/0";
      dynamicAtomInspection = upstreamSourceApps."NativeAtomBinary.inspect_dynamic/0";
      nestedInspectOptions = upstreamSourceApps."NativeNestedInspection.option_sensitive/0";
      # The programs built from Elixir's own tests (upstream), whose
      # reachability stdlibNativeCoverage also reads.
      upstreamDirectApps = let
        build = name: entry: deps:
          applicationWith upstreamDirect name entry deps;
      in {
        bitwise = build "bitwise" "NativeUpstreamBitwise.main/0" {};
        range = build "range" "NativeUpstreamRange.main/0" {};
        list = build "list" "NativeUpstreamList.main/0" {};
        string = build "string" "NativeUpstreamString.main/0" {
          cargoVendor = bigintGraphemeVendor;
          pcre2 = regexPcre2.out;
        };
        sigils = build "sigils" "NativeUpstreamSigils.main/0" {};
        regex = build "regex" "NativeUpstreamRegex.main/0" { pcre2 = regexPcre2.out; };
        integer = build "integer" "NativeUpstreamInteger.main/0" { cargoVendor = bigintVendor; ryu = floatShort; };
        keyword = build "keyword" "NativeUpstreamKeyword.main/0" { cargoVendor = bigintVendor; };
        map = build "map" "NativeUpstreamMap.main/0" { cargoVendor = bigintVendor; };
        inspect = build "inspect" "NativeUpstreamInspect.main/0" { pcre2 = regexPcre2.out; ryu = floatShort; };
        kernel = build "kernel" "NativeUpstreamKernel.main/0" {};
        comprehension = build "comprehension" "NativeUpstreamComprehension.main/0" { cargoVendor = bigintVendor; };
        "with" = build "with" "NativeUpstreamWith.main/0" { cargoVendor = bigintVendor; };
      };
      upstreamDirectComparison = pkgs.runCommand "exnative-upstream-direct-comparison" {} ''
        set -euo pipefail
        for file in ${upstreamFixtures}/*.cases; do basename "$file" .cases; done | LC_ALL=C sort > selected
        printf "%s\n" ${pkgs.lib.escapeShellArgs (builtins.attrNames upstreamDirectApps)} > compiled
        diff -u selected compiled
        ${pkgs.lib.concatStringsSep "\n" (pkgs.lib.mapAttrsToList (name: program: ''
          ${program} > ${name}.out
          diff -u ${upstreamFixtures}/${name}.cases ${name}.out
        '') upstreamDirectApps)}
        touch "$out"
      '';
      upstreamApplications = upstreamDirectApps;
      upstreamSigils = pkgs.runCommand "exnative-upstream-sigils" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        elixir -r ${./tests/upstream/sigils.ex} -e "NativeBuiltinSigils.main()" -- café > builtin-beam.out
        ${upstreamSourceApps."NativeBuiltinSigils.main/0"} café > builtin-native.out
        diff -u builtin-beam.out builtin-native.out
        for argument in empty latin with_nbsp alias integer duplicate invalid long; do
          elixir -r ${./tests/upstream/sigils.ex} -e "NativeBuiltinSigils.atom_words()" -- "$argument" > atom-beam.out
          ${upstreamSourceApps."NativeBuiltinSigils.atom_words/0"} "$argument" > atom-native.out
          diff -u atom-beam.out atom-native.out
        done
        if exn check ${./tests/upstream/sigils.ex} --native --entry NativeBuiltinSigils.unrestricted_atom_word/0 > atom-check.out 2> atom-check.err; then
          echo "an unrestricted atom word sigil unexpectedly compiled" >&2
          exit 1
        fi
        grep -F 'statically bounded set of text values' atom-check.err
        jq -e '.capabilities | has("finite-atom-words")' \
          ${upstreamSourceApps."NativeBuiltinSigils.atom_words/0".src}/reachability.json
        touch "$out"
      '';
      upstream = pkgs.runCommand "exnative-upstream-check" {
        passthru.sigils = upstreamSigils;
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
        ERL_FLAGS = "+S 2:2";
        LANG = "C.UTF-8";
      } ''
        set -eu
        test -f ${upstreamDirectComparison}
        for range in "1 9 1" "5 1 1" "7 3 -2" "-5 -5 1" "147573952589676412928 -147573952589676412928 -7"; do
          read -r first last step <<< "$range"
          elixir -r ${./tests/upstream/inspect-styles.ex} -e "NativeInspectRange.main()" -- "$first" "$last" "$step" > range-inspect-beam.out
          ${upstreamSourceApps."NativeInspectRange.main/0"} "$first" "$last" "$step" > range-inspect-native.out
          diff -u range-inspect-beam.out range-inspect-native.out
        done
        for pattern in "abc" "*abc"; do
          for modifiers in "" "show"; do
            args=("$pattern")
            if [[ -n "$modifiers" ]]; then args+=("$modifiers"); fi
            elixir -r ${./tests/upstream/regex-effects.ex} -e "NativeRegexEffects.main()" -- "''${args[@]}" > regex-beam.out
            ${upstreamSourceApps."NativeRegexEffects.main/0"} "''${args[@]}" > regex-native.out
            diff -u regex-beam.out regex-native.out
          done
        done
        elixir -r ${./tests/upstream/regex-effects.ex} -e "NativeRegexEffects.escape_only()" > escape-beam.out
        ${upstreamSourceApps."NativeRegexEffects.escape_only/0"} > escape-native.out
        diff -u escape-beam.out escape-native.out
        elixir -r ${./tests/upstream/regex-effects.ex} -e "NativeRegexEffects.names_only()" > names-beam.out
        ${upstreamSourceApps."NativeRegexEffects.names_only/0"} > names-native.out
        diff -u names-beam.out names-native.out
        args=("" "olá Straße" "İIİıi" "Σ ΣΣ AΣ́ Σ’Α' AΣ'" "ⅠΣ ⅠΣⅠ" "ὈΔΥΣΣΕΎΣ" "ﬄ ﬃ ᲊ Ᲊ")
        elixir -r ${./tests/upstream/string-case.ex} -e "NativeStringCase.main()" -- "''${args[@]}" > string-case-beam.out
        ${upstreamSourceApps."NativeStringCase.main/0"} "''${args[@]}" > string-case-native.out
        diff -u string-case-beam.out string-case-native.out
        ${upstreamAsciiCase} "aZßé" > ascii-case.out
        printf '%s\n' "AZßé" "azßé" > ascii-case-expected.out
        diff -u ascii-case-expected.out ascii-case.out
        if grep -E 'static (UPPERCASE|LOWERCASE|CASED|IGNORABLE)' ${upstreamAsciiCase.evidence}/main.rs; then
          echo "ASCII case conversion unexpectedly embedded Unicode tables" >&2
          exit 1
        fi
        elixir -r ${./tests/upstream/grapheme-range.ex} -e "NativeStringMatch.borrowed()" > affix-beam.out
        ${upstreamSourceApps."NativeStringMatch.borrowed/0"} > affix-native.out
        diff -u affix-beam.out affix-native.out
        for mode in one list; do
          for text in alphabet phantom goodbye "" café; do
            elixir -r ${./tests/upstream/grapheme-range.ex} -e "NativeStringMatch.main()" -- "$mode" "$text" > affix-beam.out
            ${upstreamSourceApps."NativeStringMatch.main/0"} "$mode" "$text" > affix-native.out
            diff -u affix-beam.out affix-native.out
          done
        done
        for atom in nil false module unicode nonatom; do
          elixir -r ${./tests/upstream/atom-binary.ex} -e "NativeAtomBinary.main()" -- "$atom" > atom-binary-beam.out
          ${upstreamSourceApps."NativeAtomBinary.main/0"} "$atom" > atom-binary-native.out
          diff -u atom-binary-beam.out atom-binary-native.out
          elixir -r ${./tests/upstream/atom-binary.ex} -e "NativeAtomBinary.raw_catch()" -- "$atom" > atom-catch-beam.out
          ${upstreamSourceApps."NativeAtomBinary.raw_catch/0"} "$atom" > atom-catch-native.out
          diff -u atom-catch-beam.out atom-catch-native.out
        done
        names=("" nil false true foo_bar@node do '++' '::' '~~~' '=>' '@' '\\' '\' '%{}'
          Elixir Elixir.Foo Elixir.Elixir Elixir.Elixir.Foo é $'e\xcc\x81' тест аdmin http_сервер Tシャツ
          T_シャツ 幻한 食べる Ω Ω! µ μ aμ $'E\xcc\x81' $'e\xcc\x81@node' 'mix-α' 🍰)
        elixir -r ${./tests/upstream/atom-binary.ex} -e 'NativeAtomBinary.inspect_dynamic()' -- "''${names[@]}" > atom-inspection-beam.out
        env -i PATH=/unavailable ${dynamicAtomInspection} "''${names[@]}" > atom-inspection-native.out
        diff -u atom-inspection-beam.out atom-inspection-native.out
        jq -e '
          .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []
        ' ${dynamicAtomInspection.evidence}/reachability.json >/dev/null
        for mode in map struct invalid; do
          for key in text status tag missing binary; do
            elixir -r ${./tests/upstream/map-get.ex} -e "NativeMapGet.main()" -- "$mode" "$key" café > map-get-beam.out
            ${upstreamSourceApps."NativeMapGet.main/0"} "$mode" "$key" café > map-get-native.out
            diff -u map-get-beam.out map-get-native.out
          done
        done
        for map in present nil absent; do
          elixir -r ${./tests/upstream/map-library.ex} -e "NativeMapLibrary.main()" -- "$map" > map-library-beam.out
          ${upstreamSourceApps."NativeMapLibrary.main/0"} "$map" > map-library-native.out
          diff -u map-library-beam.out map-library-native.out
        done
        for mode in map invalid; do
          elixir -r ${./tests/upstream/map-error.ex} -e "NativeMapUpdateError.main()" -- "$mode" > map-error-beam.out
          ${upstreamSourceApps."NativeMapUpdateError.main/0"} "$mode" > map-error-native.out
          diff -u map-error-beam.out map-error-native.out
        done
        for mode in map empty struct nonmap; do
          elixir -r ${./tests/upstream/map-key-guard.ex} -e "NativeMapKeyGuard.main()" -- "$mode" > map-guard-beam.out
          ${upstreamSourceApps."NativeMapKeyGuard.main/0"} "$mode" > map-guard-native.out
          diff -u map-guard-beam.out map-guard-native.out
        done
        elixir -r ${./tests/upstream/map-key-guard.ex} -e "NativeMapKeyGuard.new_map()" -- "last" > map-new-beam.out
        ${upstreamSourceApps."NativeMapKeyGuard.new_map/0"} "last" > map-new-native.out
        diff -u map-new-beam.out map-new-native.out
        for capture in elixir erlang quoted; do
          elixir -r ${./tests/upstream/inspect-captures.ex} -e "NativeCaptureInspection.main()" -- "$capture" > inspect-capture-beam.out
          ${upstreamSourceApps."NativeCaptureInspection.main/0"} "$capture" > inspect-capture-native.out
          diff -u inspect-capture-beam.out inspect-capture-native.out
        done
        for pattern in abc "a\\/b" "é🍊long pattern"; do
          elixir -r ${./tests/upstream/regex-effects.ex} -e "NativeRegexEffects.inspection()" -- "$pattern" > inspect-regex-beam.out
          ${upstreamSourceApps."NativeRegexEffects.inspection/0"} "$pattern" > inspect-regex-native.out
          diff -u inspect-regex-beam.out inspect-regex-native.out
        done
        elixir -r ${./tests/upstream/regex-effects.ex} -e "NativeRegexEffects.inspection_metadata()" > inspect-regex-metadata-beam.out
        ${upstreamSourceApps."NativeRegexEffects.inspection_metadata/0"} > inspect-regex-metadata-native.out
        diff -u inspect-regex-metadata-beam.out inspect-regex-metadata-native.out
        elixir -r ${./tests/upstream/inspect-options.ex} -e "NativeInspectOptions.main()" -- "é🍊more" > inspect-options-beam.out
        ${upstreamSourceApps."NativeInspectOptions.main/0"} "é🍊more" > inspect-options-native.out
        diff -u inspect-options-beam.out inspect-options-native.out
        for word in ab café "café🍊"; do
          elixir -r ${./tests/upstream/inspect-nested-protocol.ex} -e "NativeNestedInspection.main()" -- "$word" > nested-inspect-beam.out
          ${upstreamSourceApps."NativeNestedInspection.main/0"} "$word" > nested-inspect-native.out
          diff -u nested-inspect-beam.out nested-inspect-native.out
        done
        elixir -r ${./tests/upstream/inspect-nested-protocol.ex} -e "NativeNestedInspection.option_sensitive()" > nested-options-beam.out
        ${nestedInspectOptions} > nested-options-native.out
        diff -u nested-options-beam.out nested-options-native.out
        jq -e '.dependencies == [] and
          (.capabilities | has("custom-inspect")) and
          (.excluded_functions | index("Inspect.NativeNestedDocument.inspect/2") != null)' \
          ${nestedInspectOptions.evidence}/reachability.json >/dev/null
        for word in A café "café🍊"; do
          elixir -r ${./tests/upstream/inspect-colors.ex} -e "NativeInspectColors.main()" -- "$word" > inspect-colors-beam.out
          ${upstreamSourceApps."NativeInspectColors.main/0"} "$word" > inspect-colors-native.out
          diff -u inspect-colors-beam.out inspect-colors-native.out
        done
        for number in -9223372036854775808 123456789012345678901234567890 0; do
          elixir -r ${./tests/upstream/inspect-styles.ex} -e "NativeInspectStyles.main()" -- "$number" > inspect-styles-beam.out
          ${upstreamSourceApps."NativeInspectStyles.main/0"} "$number" > inspect-styles-native.out
          diff -u inspect-styles-beam.out inspect-styles-native.out
        done
        exn check ${./tests/upstream/inspect-options.ex} --native --entry NativeInspectOptions.hashed_map/0
        for word in "a deliberately long word" "é漢🍊"; do
          elixir -r ${./tests/upstream/inspect-width.ex} -e "NativeInspectWidth.main()" -- "$word" > width-beam.out
          ${upstreamSourceApps."NativeInspectWidth.main/0"} "$word" > width-native.out
          diff -u width-beam.out width-native.out
        done
        elixir -r ${./tests/upstream/stdio.ex} -e "NativeStdioPuts.main()" -- "café🍊" > stdio-beam.out 2> stdio-beam.err
        ${upstreamSourceApps."NativeStdioPuts.main/0"} "café🍊" > stdio-native.out 2> stdio-native.err
        diff -u stdio-beam.out stdio-native.out
        diff -u stdio-beam.err stdio-native.err
        elixir -r ${./tests/upstream/stdio.ex} -e 'NativeStdioPuts.invalid()' \
          > invalid-device-beam.out 2> invalid-device-beam.err
        ${upstreamSourceApps."NativeStdioPuts.invalid/0"} \
          > invalid-device-native.out 2> invalid-device-native.err
        printf '%s\n' ':badarg' | cmp - invalid-device-beam.out
        cmp invalid-device-beam.out invalid-device-native.out
        cmp invalid-device-beam.err invalid-device-native.err
        for mode in binary absent; do
          for radix in 16 1; do
            elixir -r ${./tests/upstream/stdio.ex} -e "NativeOptionalIntegerText.main()" -- "$mode" café "$radix" > parse-beam.out
            ${upstreamSourceApps."NativeOptionalIntegerText.main/0"} "$mode" café "$radix" > parse-native.out
            diff -u parse-beam.out parse-native.out
          done
        done
        elixir -r ${./tests/upstream/stdio.ex} -e "NativeOptionalIntegerText.main()" -- binary BEEF 16 > parse-beam.out
        ${upstreamSourceApps."NativeOptionalIntegerText.main/0"} binary BEEF 16 > parse-native.out
        diff -u parse-beam.out parse-native.out
        for argument in unicode decomposed number float decimal-limit exponent-limit negative-zero bits binary nil; do
          elixir -r ${./tests/upstream/inspect-scalars.ex} -e "NativeScalarInspect.main()" -- "$argument" > inspect-beam.out
          ${upstreamSourceApps."NativeScalarInspect.main/0"} "$argument" > inspect-native.out
          diff -u inspect-beam.out inspect-native.out
        done
        for date in "2024 2 29" "-9999 1 1" "9999 12 31" "-10000 4 7" "10000 2 3" "5 -3 1000" "9999 1 -9223372036854775808" "5 123456789012345678901 0" "-123456789012345678901 10 1"; do
          read -r year month day <<< "$date"
          elixir -r ${./tests/upstream/inspect-iso-date.ex} -e "NativeInspectIsoDate.main()" -- "$year" "$month" "$day" > iso-date-beam.out
          ${upstreamSourceApps."NativeInspectIsoDate.main/0"} "$year" "$month" "$day" > iso-date-native.out
          diff -u iso-date-beam.out iso-date-native.out
        done
        elixir -r ${./tests/upstream/inspect-iso-date.ex} -e "NativeInspectIsoDate.small()" > iso-date-small-beam.out
        ${upstreamSourceApps."NativeInspectIsoDate.small/0"} > iso-date-small-native.out
        diff -u iso-date-small-beam.out iso-date-small-native.out
        elixir -r ${./tests/upstream/inspect-iso-date.ex} -e "NativeInspectIsoDate.custom()" > custom-date-beam.out
        grep -Fx '~D[2024/2/29 NativeDateCustomCalendar]' custom-date-beam.out
        for entry in custom possible_custom malformed; do
          if exn check ${./tests/upstream/inspect-iso-date.ex} --native --entry "NativeInspectIsoDate.$entry/0" > iso-date-check.out 2> iso-date-check.err; then
            echo "unsupported Date inspection unexpectedly compiled: $entry" >&2
            exit 1
          fi
          grep -F 'requires a supported value layout' iso-date-check.err
        done
        for choice in midnight fractional; do
          time_args=()
          if [[ $choice == fractional ]]; then time_args+=("$choice"); fi
          elixir -r ${./tests/upstream/inspect-iso-time.ex} -e "NativeInspectIsoTime.main()" -- "''${time_args[@]}" > iso-time-beam.out
          ${upstreamSourceApps."NativeInspectIsoTime.main/0"} "''${time_args[@]}" > iso-time-native.out
          diff -u iso-time-beam.out iso-time-native.out
        done
        elixir -r ${./tests/upstream/inspect-iso-time.ex} -e "NativeInspectIsoTime.big()" > iso-time-big-beam.out
        ${upstreamSourceApps."NativeInspectIsoTime.big/0"} > iso-time-big-native.out
        diff -u iso-time-big-beam.out iso-time-big-native.out
        elixir -r ${./tests/upstream/inspect-iso-time.ex} -e "NativeInspectIsoTime.custom()" > custom-time-beam.out
        grep -Fx '~T[4.5.6.82/3 NativeTimeCustomCalendar]' custom-time-beam.out
        for entry in custom mixed invalid_hour invalid_precision malformed unproven; do
          if exn check ${./tests/upstream/inspect-iso-time.ex} --native --entry "NativeInspectIsoTime.$entry/0" > iso-time-check.out 2> iso-time-check.err; then
            echo "unsupported Time inspection unexpectedly compiled: $entry" >&2
            exit 1
          fi
          grep -F 'requires a supported value layout' iso-time-check.err
        done
        for fields in "2024 2 29" "-9999 -4 1" "9999 12 31" "-10000 -4 1" "10000 4 1" "5 1 -9223372036854775808" "5 123456789012345678901 1" "-123456789012345678901 4 1"; do
          read -r year month day <<< "$fields"
          elixir -r ${./tests/upstream/inspect-iso-naive-datetime.ex} -e "NativeInspectIsoNaiveDateTime.main()" -- "$year" "$month" "$day" > iso-naive-beam.out
          ${upstreamSourceApps."NativeInspectIsoNaiveDateTime.main/0"} "$year" "$month" "$day" > iso-naive-native.out
          diff -u iso-naive-beam.out iso-naive-native.out
        done
        elixir -r ${./tests/upstream/inspect-iso-naive-datetime.ex} -e "NativeInspectIsoNaiveDateTime.small()" > iso-naive-small-beam.out
        ${upstreamSourceApps."NativeInspectIsoNaiveDateTime.small/0"} > iso-naive-small-native.out
        diff -u iso-naive-small-beam.out iso-naive-small-native.out
        elixir -r ${./tests/upstream/inspect-iso-naive-datetime.ex} -e "NativeInspectIsoNaiveDateTime.custom()" > custom-naive-beam.out
        grep -Fx '~N[2024/2/29 3.4.5.123999/2 NativeNaiveCustomCalendar]' custom-naive-beam.out
        for entry in custom mixed unproven malformed; do
          if exn check ${./tests/upstream/inspect-iso-naive-datetime.ex} --native --entry "NativeInspectIsoNaiveDateTime.$entry/0" > iso-naive-check.out 2> iso-naive-check.err; then
            echo "unsupported NaiveDateTime inspection unexpectedly compiled: $entry" >&2
            exit 1
          fi
          grep -F 'requires a supported value layout' iso-naive-check.err
        done
        for fields in "2024 2 29 UTC" "-9999 -4 1 alias" "9999 12 31 UTC" "-10000 -4 1 alias" "10000 4 1 UTC" "5 1 -9223372036854775808 UTC" "5 123456789012345678901 1 UTC" "-123456789012345678901 4 1 alias"; do
          read -r year month day abbr <<< "$fields"
          elixir -r ${./tests/upstream/inspect-iso-utc-datetime.ex} -e "NativeInspectIsoUtcDateTime.main()" -- "$year" "$month" "$day" "$abbr" > iso-utc-beam.out
          ${upstreamSourceApps."NativeInspectIsoUtcDateTime.main/0"} "$year" "$month" "$day" "$abbr" > iso-utc-native.out
          diff -u iso-utc-beam.out iso-utc-native.out
        done
        elixir -r ${./tests/upstream/inspect-iso-utc-datetime.ex} -e "NativeInspectIsoUtcDateTime.small()" > iso-utc-small-beam.out
        ${upstreamSourceApps."NativeInspectIsoUtcDateTime.small/0"} > iso-utc-small-native.out
        diff -u iso-utc-small-beam.out iso-utc-small-native.out
        elixir -r ${./tests/upstream/inspect-iso-utc-datetime.ex} -e "NativeInspectIsoUtcDateTime.cancelled_offsets()" > offset-utc-beam.out
        grep -Fx '#DateTime<2024-02-29 03:04:05+00:00>' offset-utc-beam.out
        for entry in utc_offset std_offset cancelled_offsets custom_calendar unproven malformed; do
          if exn check ${./tests/upstream/inspect-iso-utc-datetime.ex} --native --entry "NativeInspectIsoUtcDateTime.$entry/0" > iso-utc-check.out 2> iso-utc-check.err; then
            echo "unsupported DateTime inspection unexpectedly compiled: $entry" >&2
            exit 1
          fi
          grep -F 'requires a supported value layout' iso-utc-check.err
        done
        for fields in "west 2024 EDT" "west -1 EDT" "east 2024 +0545" "zero -10000 WET" "alias 10000 UTC" "west 123456789012345678901 é demo" "utc -1 UTC" "utc 10000 UTC"; do
          read -r mode year abbreviation <<< "$fields"
          elixir -r ${./tests/upstream/inspect-iso-offset-datetime.ex} -e "NativeInspectIsoOffsetDateTime.main()" -- "$mode" "$year" "$abbreviation" > iso-offset-beam.out
          ${upstreamSourceApps."NativeInspectIsoOffsetDateTime.main/0"} "$mode" "$year" "$abbreviation" > iso-offset-native.out
          diff -u iso-offset-beam.out iso-offset-native.out
        done
        elixir -r ${./tests/upstream/inspect-iso-offset-datetime.ex} -e "NativeInspectIsoOffsetDateTime.small()" > iso-offset-small-beam.out
        ${upstreamSourceApps."NativeInspectIsoOffsetDateTime.small/0"} > iso-offset-small-native.out
        diff -u iso-offset-small-beam.out iso-offset-small-native.out
        for entry in unaligned overflow dynamic mixed_unproven malformed; do
          if exn check ${./tests/upstream/inspect-iso-offset-datetime.ex} --native --entry "NativeInspectIsoOffsetDateTime.$entry/0" > iso-offset-check.out 2> iso-offset-check.err; then
            echo "unsupported offset DateTime inspection unexpectedly compiled: $entry" >&2
            exit 1
          fi
          grep -F 'requires a supported value layout' iso-offset-check.err
        done
        for mode in empty pre build blank atom; do
          version_args=()
          if [[ $mode != empty ]]; then version_args+=("$mode"); fi
          if [[ $mode == build ]]; then version_args+=(dev.7); fi
          elixir -r ${./tests/upstream/inspect-version.ex} -e "NativeInspectVersion.main()" -- "''${version_args[@]}" > inspect-version-beam.out
          ${upstreamSourceApps."NativeInspectVersion.main/0"} "''${version_args[@]}" > inspect-version-native.out
          diff -u inspect-version-beam.out inspect-version-native.out
        done
        for entry in bad_build bad_pre bad_version; do
          if exn check ${./tests/upstream/inspect-version.ex} --native --entry "NativeInspectVersion.$entry/0" > inspect-version-check.out 2> inspect-version-check.err; then
            echo "unsupported Version inspection unexpectedly compiled: $entry" >&2
            exit 1
          fi
          grep -F 'requires a supported value layout' inspect-version-check.err
        done
        elixir -r ${./tests/upstream/inspect-scalars.ex} -e "NativeStructInspect.main()" > struct-beam.out
        ${upstreamSourceApps."NativeStructInspect.main/0"} > struct-native.out
        diff -u struct-beam.out struct-native.out
        elixir -r ${./tests/upstream/inspect-scalars.ex} -e "NativeStructInspect.custom()" > custom-inspect-beam.out
        ${upstreamSourceApps."NativeStructInspect.custom/0"} > custom-inspect-native.out
        diff -u custom-inspect-beam.out custom-inspect-native.out
        for word in café "é🍊" ""; do
          elixir -r ${./tests/upstream/inspect-protocol-options.ex} -e "NativeOptionInspection.main()" -- "$word" > protocol-options-beam.out
          ${upstreamSourceApps."NativeOptionInspection.main/0"} "$word" > protocol-options-native.out
          diff -u protocol-options-beam.out protocol-options-native.out
        done
        if exn check ${./tests/upstream/inspect-scalars.ex} --native --entry NativeStructInspect.custom_raising/0 > custom-inspect.out 2> custom-inspect.err; then
          echo "raising custom inspection unexpectedly compiled without Inspect.Error formatting" >&2
          exit 1
        fi
        grep -F 'must return a binary, a list of binary fragments, or a supported group without raising' custom-inspect.err
        for word in "" café "é🍊"; do
          elixir -r ${./tests/upstream/inspect-algebra-flat.ex} -e "NativeFlatInspection.main()" -- "$word" > algebra-flat-beam.out
          ${upstreamSourceApps."NativeFlatInspection.main/0"} "$word" > algebra-flat-native.out
          diff -u algebra-flat-beam.out algebra-flat-native.out
        done
        elixir -r ${./tests/upstream/inspect-algebra-flat.ex} -e "NativeFlatInspection.nested_empty()" > algebra-controls.out
        diff -u <(printf '%s\n' '[:start, :stop]') algebra-controls.out
        for entry in unsupported raising nested_empty; do
          if exn check ${./tests/upstream/inspect-algebra-flat.ex} --native --entry "NativeFlatInspection.$entry/0" > algebra-unsupported.out 2> algebra-unsupported.err; then
            echo "unsupported Inspect document unexpectedly compiled: $entry" >&2
            exit 1
          fi
          case "$entry" in
            unsupported|raising) grep -F 'must return a binary, a list of binary fragments, or a supported group without raising' algebra-unsupported.err ;;
            nested_empty) grep -F 'may return an empty list in nested inspection' algebra-unsupported.err ;;
          esac
        done
        for word in "" café "é🍊"; do
          for separator in "" "~" "é!"; do
            elixir -r ${./tests/upstream/inspect-algebra-group.ex} -e "NativeGroupedInspect.main()" -- "$word" "$separator" > algebra-group-beam.out
            ${upstreamSourceApps."NativeGroupedInspect.main/0"} "$word" "$separator" > algebra-group-native.out
            diff -u algebra-group-beam.out algebra-group-native.out
          done
        done
        for entry in finite_list inner_group; do
          if exn check ${./tests/upstream/inspect-algebra-group.ex} --native --entry "NativeGroupedInspect.$entry/0" > algebra-group-unsupported.out 2> algebra-group-unsupported.err; then
            echo "unsupported grouped Inspect document unexpectedly compiled: $entry" >&2
            exit 1
          fi
          case "$entry" in
            finite_list) grep -F 'finite-width custom Inspect groups require a top-level document or a tuple with scalar siblings' algebra-group-unsupported.err ;;
            inner_group) grep -F 'strict breaks without inner groups' algebra-group-unsupported.err ;;
          esac
        done
        for word in "" left "é🍊"; do
          for separator in "" "é!"; do
            elixir -r ${./tests/upstream/inspect-algebra-nest.ex} -e "NativeNestInspect.main()" -- "$word" "$separator" > algebra-nest-beam.out
            ${upstreamSourceApps."NativeNestInspect.main/0"} "$word" "$separator" > algebra-nest-native.out
            diff -u algebra-nest-beam.out algebra-nest-native.out
          done
        done
        exn explain-reachability ${./tests/upstream/inspect-algebra-nest.ex} --native --entry NativeNestInspect.main/0 > algebra-nest-graph.json
        jq -e '(.capabilities | has("custom-inspect")) and
          (.adapters | has("Inspect.Algebra.nest/2") and has("Inspect.Algebra.nest/3")) and
          .dependencies == []' algebra-nest-graph.json >/dev/null
        for entry in cursor reset negative dynamic dynamic_mode invalid_mode inner_group; do
          if exn check ${./tests/upstream/inspect-algebra-nest.ex} --native --entry "NativeNestInspect.$entry/0" > algebra-nest-check.out 2> algebra-nest-check.err; then
            echo "unsupported nested Inspect document unexpectedly compiled: $entry" >&2
            exit 1
          fi
          case "$entry" in
            cursor|reset|negative|dynamic) grep -F 'requires a supported nonnegative literal indentation' algebra-nest-check.err ;;
            dynamic_mode|invalid_mode) grep -F 'requires a literal :always or :break mode' algebra-nest-check.err ;;
            inner_group) grep -F 'strict breaks without inner groups' algebra-nest-check.err ;;
          esac
        done
        for text in "" café; do
          elixir -r ${./tests/upstream/inspect-scalars.ex} -e "NativeMapInspect.main()" -- "$text" > map-beam.out
          ${upstreamSourceApps."NativeMapInspect.main/0"} "$text" > map-native.out
          diff -u map-beam.out map-native.out
        done
        exn check ${./tests/upstream/inspect-scalars.ex} --native --entry NativeMapInspect.unsorted/0
        if exn check ${./tests/upstream/inspect-scalars.ex} --native --entry NativeMapInspectStructTag.main/0 > map-tag.out 2> map-tag.err; then
          echo "map with a possible struct tag unexpectedly compiled" >&2
          exit 1
        fi
        grep -F 'requires a supported value layout' map-tag.err
        for mode in quoted alias prefix tuple; do
          elixir -r ${./tests/upstream/inspect-sorted-keys.ex} -e "NativeSortedMapKeys.main()" -- "$mode" café > sorted-keys-beam.out
          ${upstreamSourceApps."NativeSortedMapKeys.main/0"} "$mode" café > sorted-keys-native.out
          diff -u sorted-keys-beam.out sorted-keys-native.out
        done
        elixir -r ${./tests/upstream/inspect-sorted-keys.ex} -e "NativeSortedMapKeys.struct_tag(); NativeSortedMapKeys.float_key()" -- record > sorted-key-controls.out
        grep -Fx '%NativeSortedKeyRecord{label: "record"}' sorted-key-controls.out
        grep -Fx '%{{:n, 1.0} => "a", {:n, 1} => "z"}' sorted-key-controls.out
        exn check ${./tests/upstream/inspect-sorted-keys.ex} --native --entry NativeSortedMapKeys.unsorted/0
        for entry in struct_tag float_key; do
          if exn check ${./tests/upstream/inspect-sorted-keys.ex} --native --entry "NativeSortedMapKeys.$entry/0" > sorted-key-check.out 2> sorted-key-check.err; then
            echo "unsupported sorted map key case unexpectedly compiled: $entry" >&2
            exit 1
          fi
          grep -F 'requires a supported value layout' sorted-key-check.err
        done
        elixir -r ${./tests/upstream/inspect-sorted-float-maps.ex} -e "NativeInspectSortedFloatMaps.main()" > sorted-float-map-beam.out
        ${upstreamSourceApps."NativeInspectSortedFloatMaps.main/0"} > sorted-float-map-native.out
        diff -u sorted-float-map-beam.out sorted-float-map-native.out
        elixir -r ${./tests/upstream/inspect-sorted-float-maps.ex} -e "NativeInspectSortedFloatMaps.signed_zero()" > tied-float-map-beam.out
        grep -Fx '%{0.0 => :a, -0.0 => :z}' tied-float-map-beam.out
        elixir -r ${./tests/upstream/inspect-sorted-float-maps.ex} -e "NativeInspectSortedFloatMaps.mixed_numeric()" > tied-numeric-map-beam.out
        grep -Fx '%{1.0 => :a, 1 => :z}' tied-numeric-map-beam.out
        exn check ${./tests/upstream/inspect-sorted-float-maps.ex} --native --entry NativeInspectSortedFloatMaps.unordered/0
        for entry in signed_zero mixed_numeric unproven inserted collected mixed_layouts; do
          if exn check ${./tests/upstream/inspect-sorted-float-maps.ex} --native --entry "NativeInspectSortedFloatMaps.$entry/0" > sorted-float-map-check.out 2> sorted-float-map-check.err; then
            echo "unsupported float map inspection unexpectedly compiled: $entry" >&2
            exit 1
          fi
          grep -F 'requires a supported value layout' sorted-float-map-check.err
        done
        for order in forward reverse; do
          if [[ "$order" == forward ]]; then
            first=exnative_flatmap_probe_alpha
            second=exnative_flatmap_probe_zeta
            expected='%{exnative_flatmap_probe_alpha: "alpha value", exnative_flatmap_probe_zeta: "zeta value"}'
          else
            first=exnative_flatmap_probe_zeta
            second=exnative_flatmap_probe_alpha
            expected='%{exnative_flatmap_probe_zeta: "zeta value", exnative_flatmap_probe_alpha: "alpha value"}'
          fi
          for mode in atom other tuple; do
            elixir -e '
              [path, first, second, mode, word] = System.argv()
              Enum.each([first, second], &String.to_atom/1)
              Code.require_file(path)
              NativeDefaultFlatMaps.render(mode, word)
              NativeDefaultFlatMaps.atom_order()
            ' -- ${./tests/upstream/inspect-default-flat-maps.ex} "$first" "$second" "$mode" café > flat-maps-beam.out
            ${upstreamSourceApps."NativeDefaultFlatMaps.main/0"} "$mode" café > flat-maps-native.out
            diff -u <(sed '$d' flat-maps-beam.out) flat-maps-native.out
            diff -u <(printf '%s\n' "$expected") <(tail -1 flat-maps-beam.out)
          done
        done
        for entry in atom_order two_possible_atoms too_large; do
          exn check ${./tests/upstream/inspect-default-flat-maps.ex} --native --entry "NativeDefaultFlatMaps.$entry/0"
        done
        if exn check ${./tests/upstream/inspect-default-flat-maps.ex} --native --entry NativeDefaultFlatMaps.possible_struct/0 > flat-map-check.out 2> flat-map-check.err; then
          echo "possible struct tag unexpectedly compiled" >&2
          exit 1
        fi
        grep -F "requires a supported value layout" flat-map-check.err
        for size in 0 1 198 199 200 201 4096 4097 5000; do
          elixir -r ${./tests/upstream/inspect-scalars.ex} -e "NativeStructuredInspect.main()" -- "$size" > collection-beam.out
          ${upstreamSourceApps."NativeStructuredInspect.main/0"} "$size" > collection-native.out
          diff -u collection-beam.out collection-native.out
        done
        test -e ${upstreamSigils}
        for argument in integer float; do
          elixir -r ${./tests/upstream/floor-div.ex} -e "NativeUpstreamFloorDiv.main()" -- "$argument" > floor-beam.out
          ${upstreamSourceApps."NativeUpstreamFloorDiv.main/0"} "$argument" > floor-native.out
          diff -u floor-beam.out floor-native.out
        done
        for argument in valid bad-input bad-base bad-both float-base huge-base wide byte-rest bad-text; do
          elixir -r ${./tests/upstream/floor-div.ex} -e "NativeIntegerPrefix.main()" -- "$argument" > prefix-beam.out
          ${upstreamSourceApps."NativeIntegerPrefix.main/0"} "$argument" > prefix-native.out
          diff -u prefix-beam.out prefix-native.out
        done
        elixir -r ${./tests/upstream/floor-div.ex} -e "NativeIntegerPrefix.default_small()" > small-prefix-beam.out
        ${upstreamSourceApps."NativeIntegerPrefix.default_small/0"} > small-prefix-native.out
        diff -u small-prefix-beam.out small-prefix-native.out
        for argument in "" "missing" "value"; do
          args=()
          if [[ -n "$argument" ]]; then args+=("$argument" final); fi
          elixir -r ${./tests/upstream/list-effects.ex} -e "NativeListEffects.main()" -- "''${args[@]}" > list-beam.out
          ${upstreamSourceApps."NativeListEffects.main/0"} "''${args[@]}" > list-native.out
          diff -u list-beam.out list-native.out
        done
        for argument in "" scalar atom list argv; do
          args=()
          if [[ -n "$argument" ]]; then args+=("$argument" final); fi
          elixir -r ${./tests/upstream/list-effects.ex} -e "NativeListEffects.wrap()" -- "''${args[@]}" > wrap-beam.out
          ${upstreamSourceApps."NativeListEffects.wrap/0"} "''${args[@]}" > wrap-native.out
          diff -u wrap-beam.out wrap-native.out
        done
        for argument in proper cons tail; do
          elixir -r ${./tests/upstream/list-effects.ex} -e "NativeListEffects.improper()" -- "$argument" > cons-beam.out
          ${upstreamSourceApps."NativeListEffects.improper/0"} "$argument" > cons-native.out
          diff -u cons-beam.out cons-native.out
        done
        for count in 0 1 2 3 16 256; do
          elixir -r ${./tests/upstream/list-effects.ex} -e "NativeListEffects.variable_improper()" -- "$count" > variable-beam.out
          ${upstreamSourceApps."NativeListEffects.variable_improper/0"} "$count" > variable-native.out
          diff -u variable-beam.out variable-native.out
        done
        for pair in "0 0" "-2 2" "-4 1" "-7000000000000000000000 2" "8000000000000000000000 2" "1 9000000000000000000000" "-2 -1"; do
          read -r index width <<< "$pair"
          elixir -r ${./tests/upstream/grapheme-range.ex} -e "NativeGraphemeRange.main()" -- "$index" "$width" > text-beam.out
          ${upstreamSourceApps."NativeGraphemeRange.main/0"} "$index" "$width" > text-native.out
          diff -u text-beam.out text-native.out
        done
        elixir -r ${./tests/upstream/grapheme-range.ex} -e "NativeUtf8Traversal.reverse()" > reverse-beam.out
        ${upstreamSourceApps."NativeUtf8Traversal.reverse/0"} > reverse-native.out
        diff -u reverse-beam.out reverse-native.out
        elixir -r ${./tests/upstream/grapheme-range.ex} -e "NativeUtf8Traversal.codepoints()" > codepoints-beam.out
        ${upstreamCodepoints} > codepoints-native.out
        diff -u codepoints-beam.out codepoints-native.out
        if [[ "$(< ${upstreamCodepoints.evidence}/Cargo.lock)" == *unicode-segmentation* ]]; then
          echo "UTF-8 code point traversal unexpectedly linked grapheme segmentation" >&2
          exit 1
        fi
        echo "Pinned Elixir Bitwise and selected Map, Kernel, Integer, Regex, List, String, sigil, with, comprehension, and Inspect tests passed as native programs"
        touch "$out"
      '';
      etf = pkgs.runCommand "exnative-etf-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${./tests/etf/check.sh} ${cliHelpersFor "etf"}/cli-helpers.sh ${applicationPaths "etf" {
          bounded = etfWorker;
          binary = etfBinaryWorker;
          integer = etfIntegerWorker;
          atom = etfAtomWorker;
          term = etfTermWorker;
          prime = primeJobWorker;
        }} ${./tests/etf/peer.exs} ${./examples/job-runner.ex} ${./examples/prime-job.ex} ${./tests/etf/job-runner.exs}
        touch "$out"
      '';
      cFixtures = pkgs.pkgsMusl.stdenv.mkDerivation {
        pname = "exnative-c-scalars";
        version = "0";
        dontUnpack = true;
        strictDeps = true;
        buildPhase = ''
          cp -- ${./tests/ffi/scalars.c} scalars.c
          "$CC" -std=c11 -O2 -pthread -c scalars.c -o scalars.o
          "$AR" rcs libexnative-fixture.a scalars.o
          "$CC" -std=c11 -O2 -static -pthread -DEXN_C_ORACLE scalars.c -o oracle
        '';
        installPhase = ''
          mkdir -p "$out"
          cp libexnative-fixture.a oracle "$out/"
        '';
      };
      cScalars = applicationWith ./tests/ffi "scalars" "NativeCScalars.main/0" {
        cargoVendor = bigintVendor;
        ryu = floatShort;
        cArchives = [ "${cFixtures}/libexnative-fixture.a" ];
      };
      cCallbacks = applicationWith ./tests/ffi "callbacks" "NativeCCallback.main/0" {
        cargoVendor = bigintVendor;
        ryu = floatShort;
        cArchives = [ "${cFixtures}/libexnative-fixture.a" ];
      };
      rustCrateArchive = pkgs.runCommand "exnative-byte-ranks-archive" {
        nativeBuildInputs = [ rust pkgs.binutils ];
      } ''
        export CARGO_HOME="$TMPDIR/cargo"
        export CARGO_TARGET_DIR="$TMPDIR/target"
        cargo rustc --manifest-path ${./examples/rust-crate}/Cargo.toml \
          --frozen --offline --release --target ${target} --lib -- \
          -Ccodegen-units=1 -Cpanic=abort --emit=obj="$TMPDIR/byte-ranks.o"
        nm -u "$TMPDIR/byte-ranks.o" > undefined
        if grep -Ev ' U (memcpy|memset)$' undefined; then exit 1; fi
        mkdir -p "$out"
        ar rcs "$out/libexnative_byte_ranks.a" "$TMPDIR/byte-ranks.o"
      '';
      rustCrateExample = applicationWith ./examples "ffi-rust" "ExNativeRustRanks.main/0" {
        cargoVendor = bigintVendor;
        cArchives = [ "${rustCrateArchive}/libexnative_byte_ranks.a" ];
      };
      nifProbe = pkgs.stdenv.mkDerivation {
        pname = "exnative-beam-nif-probe";
        version = "0";
        dontUnpack = true;
        buildPhase = ''
          "$CC" -std=c11 -O2 -fPIC -shared -I${beam.erlang}/lib/erlang/usr/include ${./tests/ffi/nif.c} -o probe.so
        '';
        installPhase = ''
          install -Dm755 probe.so "$out/probe.so"
        '';
      };
      sharedLibraries = sharedLibrariesFor pkgs.stdenv;
      sharedLibrariesFor = stdenv: stdenv.mkDerivation {
        pname = "exnative-shared-fixtures";
        version = "0";
        dontUnpack = true;
        buildPhase = ''
          # Keep the source store hash out of the ELF file symbol.
          cp ${./tests/ffi/shared.c} shared.c
          "$CC" -std=c11 -O2 -shared -fPIC -Dbase_increment=20 shared.c -o "library one.so"
          "$CC" -std=c11 -O2 -shared -fPIC -Dbase_increment=200 shared.c -o "library two.so"
        '';
        # The freestanding fixtures only use integer arithmetic and the
        # supplied callback. Avoid embedding the cross sysroot in .dynstr.
        env = pkgs.lib.optionalAttrs stdenv.hostPlatform.isAarch64 {
          NIX_DONT_SET_RPATH = "1";
          NIX_CFLAGS_COMPILE = "-nostdlib";
        };
        installPhase = ''
          mkdir -p "$out"
          cp "library one.so" "library two.so" "$out/"
        '';
      };
      sharedLibraryApplication = applicationWith ./tests/ffi "shared" "NativeSharedLibrary.main/0" {
        dynamic = true;
        cargoVendor = bigintVendor;
        ryu = dynamicFloatShort;
        relativeSource = true;
      };
      ffi = pkgs.runCommand "exnative-c-scalar-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq pkgs.binutils ];
        passthru = { inherit cFixtures sharedLibraries; };
      } ''
        bash ${./tests/ffi/check.sh} ${cliHelpersFor "ffi"}/cli-helpers.sh ${independentCompiler}/bin/exn ${./tests/ffi/scalars.ex} \
          ${cScalars} ${cScalars.evidence} ${cFixtures}/oracle ${./tests/ffi/callbacks.ex} ${cCallbacks}
        env -i PATH=/unavailable ${rustCrateExample} > rust-crate.actual
        printf '%s\n' 1819 0 2147516416 18446744073709551615 14 1819 true > rust-crate.expected
        diff -u rust-crate.expected rust-crate.actual
        readelf -lW ${rustCrateExample} > rust-crate.headers
        if grep -Eq 'INTERP|/nix/store/' rust-crate.headers; then exit 1; fi
        nm -D ${nifProbe}/probe.so > nif.symbols
        grep -E ' T nif_init$' nif.symbols
        for symbol in enif_get_int enif_make_int enif_make_badarg; do
          grep -F " U $symbol" nif.symbols
        done
        ERL_FLAGS='+S 2:2 +fnu' elixir -r ${./tests/ffi/nif.ex} -e 'ExNativeNifProbe.main()' -- ${nifProbe}/probe
        if exn check ${./tests/ffi/nif.ex} --native --entry ExNativeNifProbe.main/0 --diagnostics json 2> nif.rejected; then exit 1; fi
        jq -e '.code == "EXN-CALL" and .message == "no native definition or adapter for erlang.load_nif/2"' nif.rejected
        readelf -lW ${sharedLibraryApplication} | grep -F '[Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]'
        readelf -dW ${sharedLibraryApplication} > dynamic
        if grep -Eq '\((RPATH|RUNPATH)\)|/nix/store/' dynamic; then exit 1; fi
        if grep -aFq '/nix/store/' ${sharedLibraryApplication}; then exit 1; fi
        # Nix build sandboxes omit the system interpreter path. Exercise the
        # same executable with the declared development GNU ABI.
        run_shared() {
          ${gnuLoader} --library-path "${gnuLibraryPath}" ${sharedLibraryApplication} "$@"
        }
        run_shared "${sharedLibraries}/library one.so" "${sharedLibraries}/library two.so" > actual
        printf '%s\n' library value 31 32 211 33 2.5 24 54 > expected
        diff -u expected actual
        if run_shared missing "$TMPDIR/absent.so" 2> missing.err; then exit 1; fi
        grep -F 'could not load C library' missing.err
        if run_shared symbol "${sharedLibraries}/library one.so" 2> symbol.err; then exit 1; fi
        grep -F 'could not resolve C symbol "no_such_function"' symbol.err
        if run_shared nul 2> nul.err; then exit 1; fi
        grep -Fx '** (ArgumentError) C shared library path contains a NUL byte' nul.err
        if exn check ${./tests/ffi/shared.ex} --native --entry NativeSharedLibrary.bad_path/0 2> path.err; then exit 1; fi
        grep -F 'a C shared library path must be a binary' path.err
        if exn build ${./tests/ffi/shared.ex} --native --entry NativeSharedLibrary.main/0 --out require-dynamic 2> profile.err; then exit 1; fi
        grep -F 'building a program with shared C calls requires --dynamic' profile.err
        test ! -e require-dynamic
        touch "$out"
      '';
      snippetFixtures = ./tests/snippets;
      snippetApplications = {
        population = applicationFor snippetFixtures "workloads" "NativeSnippetWorkloads.population/0" bigintVendor;
        reverse = applicationFor snippetFixtures "workloads" "NativeSnippetWorkloads.reverse/0" null;
        greet = applicationFor snippetFixtures "workloads" "NativeSnippetWorkloads.greet/0" null;
        repeat_values = applicationFor snippetFixtures "workloads" "NativeSnippetWorkloads.repeat_values/0" bigintVendor;
        fibonacci = applicationFor snippetFixtures "workloads" "NativeSnippetWorkloads.fibonacci/0" bigintVendor;
        stream_iterate = applicationFor snippetFixtures "stream" "NativeStreamIterate.main/0" bigintVendor;
        stream_unfold = applicationFor snippetFixtures "stream" "NativeStreamUnfold.main/0" bigintVendor;
        numbers_to_words = applicationFor snippetFixtures "numbers-to-words" "NativeNumbersToWords.main/0" bigintVendor;
        recursive_lists = applicationFor snippetFixtures "numbers-to-words" "NativeNumbersToWords.recursive_lists/0" bigintVendor;
        deep_values = applicationFor snippetFixtures "find-deep-values" "NativeDeepValues.main/0" null;
        flat_map_effects = applicationFor snippetFixtures "find-deep-values" "NativeDeepValues.effects/0" null;
        side_by_side = applicationFor snippetFixtures "side-by-side" "NativeSideBySide.main/0" null;
        closure_pin = applicationFor snippetFixtures "closure-pin" "NativeClosurePin.main/0" null;
        sparkline_idea = applicationWith snippetFixtures "sparkline-idea" "NativeSparklineIdea.main/0" {
          pcre2 = regexPcre2.out;
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        map_field = applicationFor snippetFixtures "sparkline-idea" "NativeMapFieldProof.main/0" null;
        myers_apply = applicationFor snippetFixtures "myers-diff-apply" "NativeMyersApply.main/0" bigintGraphemeVendor;
        do_block = applicationFor snippetFixtures "do-block" "OriginalDoWhat.main/0" null;
        keyword_lookup = applicationFor snippetFixtures "do-block" "NativeKeywordLookup.main/0" null;
        upto100 = applicationFor snippetFixtures "upto100" "Upto100.go/0" bigintVendor;
        streaming_fizzbuzz = applicationFor snippetFixtures "streaming-fizzbuzz" "OriginalStreamingFizzBuzz.main/0" bigintVendor;
        xml_parser = applicationWith snippetFixtures "xml-parser" "NativeXmlInspect.main/0" {
          pcre2 = regexPcre2.out;
        };
        xml_error = applicationWith snippetFixtures "xml-parser" "NativeXmlChecks.uncaught/0" {
          pcre2 = regexPcre2.out;
        };
        iodata = applicationFor snippetFixtures "xml-parser" "NativeXmlChecks.raw_bytes/0" null;
        mandelbrot = applicationFor snippetFixtures "mandelbrot" "Mandelbrot.set/0" bigintVendor;
        parallel = applicationTargetWith "actor" snippetFixtures "parallel" "NativeParallelMap.main/0" {
          inherit actorVendor;
          cargoVendor = bigintVendor;
        };
        streaming_pi = applicationFor snippetFixtures "streaming-pi" "NativeStreamingPi.main/0" bigintVendor;
        streaming_pi_protocol = applicationFor snippetFixtures "streaming-pi" "StreamingPiResourceReduction.main/0" bigintVendor;
        streaming_pi_cli = applicationFor snippetFixtures "streaming-pi" "NativeStreamingPiCli.main/0" bigintVendor;
        for_syntax = applicationWith snippetFixtures "for-syntax" "NativeForSyntax.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        string_myers = applicationFor snippetFixtures "myers-diff-apply" "NativeStringMyers.main/0" graphemeVendor;
        tails = applicationFor snippetFixtures "more-samples" "NativeAdditionalSamples.tails/0" null;
        halton = applicationFor snippetFixtures "more-samples" "NativeAdditionalSamples.halton/0" bigintVendor;
        cookie = applicationFor snippetFixtures "more-samples" "NativeAdditionalSamples.cookie/0" null;
        stream_resource = applicationFor snippetFixtures "resource" "NativeResourceStream.main/0" bigintVendor;
        population_benchmark = applicationFor snippetFixtures "workloads" "NativeSnippetWorkloads.population_benchmark/0" bigintVendor;
        population_warmed = applicationFor snippetFixtures "workloads" "NativeSnippetWorkloads.population_warmed/0" bigintVendor;
        maze-render = applicationFor snippetFixtures "maze" "Maze.render_fixture/0" bigintVendor;
        maze-render-benchmark = applicationFor snippetFixtures "maze" "Maze.benchmark/0" bigintVendor;
        duplicate = applicationFor snippetFixtures "maze" "Maze.repeat_fixture/0" bigintVendor;
        fizzbuzz = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.fizzbuzz/0" bigintVendor;
        functional_fizzbuzz = applicationFor snippetFixtures "functional-fizzbuzz" "NativeFunctionalFizzbuzz.main/0" bigintVendor;
        rle = applicationFor snippetFixtures "rle" "NativeRle.main/0" bigintVendor;
        regex_exercise = applicationFor snippetFixtures "regex-exercise" "NativeRegexExercise.main/0" null;
        random = applicationFor snippetFixtures "random" "NativeRandomFixture.main/0" bigintVendor;
        gambling = applicationWith snippetFixtures "gambling" "NativeGambling.main/0" {
          cargoVendor = bigintVendor;
          ryu = floatShort;
        };
        random_draws = applicationFor snippetFixtures "gambling" "NativeRandomDraws.main/0" bigintVendor;
        maze_generation = applicationFor snippetFixtures "maze-generation" "NativeMazeGeneration.main/0" bigintVendor;
        maze_benchmark = applicationFor snippetFixtures "maze-generation" "NativeMazeGeneration.benchmark/0" bigintVendor;
        maze_benchmark_fast = applicationWith snippetFixtures "maze-generation" "NativeMazeGeneration.benchmark/0" {
          inherit fastAllocator;
          cargoVendor = bigintVendor;
        };
        factorial = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.factorial/0" bigintVendor;
        plain_factorial = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.plain_factorial/0" bigintVendor;
        fixed_factorial = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.fixed_factorial/0" bigintVendor;
        damerau = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.damerau/0" bigintGraphemeVendor;
        quicksort = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.quicksort/0" bigintVendor;
        collection_division = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.collection_division/0" bigintVendor;
        printable = applicationFor snippetFixtures "printable" "NativePrintableSnippet.main/0" bigintVendor;
        sparkline = applicationWith snippetFixtures "sparkline" "NativeFloatParse.main/0" {
          cargoVendor = bigintVendor;
          pcre2 = regexPcre2.out;
          ryu = floatShort;
        };
        transpose = applicationFor snippetFixtures "recursive_layouts" "NativeRecursiveSnippets.transpose/0" bigintVendor;
        distance_one = applicationWith snippetFixtures "recursive_layouts" "NativeRecursiveSnippets.distance_one/0" {
          cargoVendor = graphemeVendor;
          pcre2 = regexPcre2.out;
        };
        integer_power = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.integer_power/0" bigintVendor;
        id3 = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.id3/0" bigintVendor;
        ordered = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.ordered/0" null;
        power_of_two = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.power_of_two/0" bigintVendor;
        returning = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.returning/0" null;
        caesar = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.caesar/0" bigintVendor;
        uuid = applicationFor snippetFixtures "additional" "NativeAdditionalSnippets.uuid/0" null;
      };
      snippets = pkgs.runCommand "exnative-snippets-check" {
        nativeBuildInputs = [ independentCompiler elixir beam.erlang pkgs.jq ];
      } ''
        bash ${snippetFixtures}/check.sh ${cliHelpersFor "snippets"}/cli-helpers.sh ${snippetFixtures} ${applicationPaths "snippets" snippetApplications}
        touch "$out"
      '';
      hostCheck = pkgs.writeShellApplication {
        name = "exnative-host-check";
        runtimeInputs = [ pkgs.jq pkgs.gnutar pkgs.bubblewrap pkgs.binutils pkgs.wasmtime elixir beam.erlang ];
        text = ''
          export EXN_PROGRESS_LIMIT=${./tests/progress-limit.sh} EXN_CLI_HELPERS=${./tests/cli-helpers.sh}
          exec bash ${./tests/m1/host.sh} ${pathExport} ${fixtures}/hello.ex ${./tests/ffi/scalars.ex} ${cFixtures} \
            ${./tests/ffi/shared.ex} ${sharedLibraries} ${./examples/actor-lifecycle.ex} \
            ${gnuLoader} "${gnuLibraryPath}"
        '';
      };
      windowsHostCheck = pkgs.writeShellApplication {
        name = "exnative-windows-host-check";
        runtimeInputs = [
          pkgs.nix pkgs.coreutils pkgs.diffutils pkgs.gawk pkgs.gnugrep pkgs.jq
          pkgs.llvmPackages.llvm pkgs.wine64Packages.minimal elixir beam.erlang
        ];
        text = ''
          exec bash ${./tests/m1/windows-host.sh} ${cliHelpersFor "windows"}/cli-helpers.sh ${labeledCompiler} ${sdkFixture} \
            ${./tests/m1/cross-target.ex} ${./tests/ffi/scalars.ex} \
            ${./tests/m1/check-windows-pe.sh} ${./tests/m1/check-windows-wine.sh}
        '';
      };
      windowsArm64GuestCheck = options: import ./nix/windows-arm64-wine-check.nix ({
        inherit pkgs independentCompiler independentGeneratedRust beam windowsRust windowsArm64Rust allocatorSource;
        guest = import nixpkgs { system = "aarch64-linux"; };
      } // options);
      windowsArm64WineCheck = windowsArm64GuestCheck { };
      windowsArm64CompilerWineCheck = windowsArm64GuestCheck { hostCompiler = windowsArm64Compiler; };
      benchmark = pkgs.writeShellApplication {
        name = "exnative-benchmark";
        # Use the same compiler as nix build, including the pinned math sources.
        # Elixir runs the comparison driver and both reference workloads.
        runtimeInputs = [ labeledCompiler elixir beam.erlang pkgs.util-linux ];
        text = ''
          export ERL_FLAGS="+S 2:2"
          exec elixir ${./benchmarks/run.exs} ${./benchmarks/sequential.ex} ${./benchmarks/mailbox.ex} ${./examples/parallel-mandelbrot.ex} "$@"
        '';
      };
      phoenixBenchmark = import ./benchmarks/http/phoenix/bench-package.nix { inherit pkgs; };
      phoenixAcceptance = import ./nix/phoenix-acceptance.nix { inherit pkgs; };
      phoenixNative = import ./nix/phoenix-native.nix {
        inherit pkgs independentCompiler;
        compiler = mixCompiler;
        acceptance = phoenixAcceptance;
        rebar3 = beam.rebar3;
      };
      httpBenchmark = pkgs.writeShellApplication {
        name = "exnative-http-benchmark";
        runtimeInputs = [ pkgs.bash pkgs.bubblewrap pkgs.coreutils pkgs.util-linux ];
        text = ''
          exec bash ${./benchmarks/http/run.sh} \
            ${pkgs.lib.makeBinPath [ pkgs.bash pkgs.coreutils pkgs.util-linux beam.erlang ]} \
            ${elixir}/bin/elixir ${./benchmarks/http/measure.exs} \
            ${networkApplications.http-loopback} ${phoenixBenchmark}/bin/exnative_phoenix_benchmark "$@"
        '';
      };
      applicationNotices = import ./nix/application-notices.nix {
        inherit pkgs rust elixir regexPcre2 fastAllocator;
        erlang = beam.erlang;
        vendors = [ bigintVendor graphemeVendor mathVendor coreMathVendor smallAllocatorVendor networkVendor tlsVendor ];
      };
      releaseCheck = pkgs.runCommand "exnative-release-completeness" {
        inherit src;
        nativeBuildInputs = [ pkgs.jq ];
      } ''
        (cd ${applicationNotices} && sha256sum --check --strict SHA256SUMS)
        bash ${./tests/m0/release.sh} "$src" ${./LICENSE} ${./crates/exnative-cli/Cargo.toml} ${applicationNotices}
        touch "$out"
      '';
      macosPackages = {
        macos-arm64-host = macosArm64Host;
        macos-arm64-sdk-host = macosSdkHost;
        portable-macos-arm64-otp = macosPortableOtp;
        portable-macos-arm64-frontend-check = macosPortableFrontendCheck;
        portable-macos-arm64-rust = macosPortableRust;
        sdk-macos-arm64 = macosSdk;
        sdk-macos-arm64-archive = sdkArchive darwin "macos-arm64" macosSdk;
        sdk-macos-arm64-check = macosSdkCheck;
        sdk-macos-arm64-link-check = macosSdkLinkCheck;
        compiler-macos-arm64 = macosArm64Compiler;
        macos-arm64-app-probe = macosArm64App;
        macos-arm64-dependencies = macosArm64Dependencies;
        macos-arm64-development = macosArm64App.development;
        macos-arm64-development-check = macosArm64App.developmentCheck;
      };
    in
    {
      inherit independentCheckDerivations;
      stockControl = stockMapPathControl.src.drvPath;
      devShells.${system}.default = pkgs.mkShell { packages = tools; };
      # Outside packages and checks, which every evaluation of the flake's
      # outputs reaches: the pilot needs the ca-derivations feature.
      legacyPackages.${system} = {
        framePathComparison = applicationFixtures.framePaths.comparison;
        inherit raiseProfilesCheck regexJitCheck arm64JitSharing erlangSurveyCheck erlangManifestComparison erlangActorComparison;
        erlangNativeSurvey = pkgs.runCommand "exnative-erlang-native-survey" { nativeBuildInputs = [ pkgs.jq ]; } ''
          bash ${./tests/erlang/native_survey.sh} ${independentCompiler}/bin/exn ${erlangNativeProject} "$NIX_BUILD_CORES" >"$out"
        '';
        inherit caPilot upstreamDirect upstreamDirectComparison applicationComparison reportComparison registryComparison erlangSourceComparison projectSourceComparison projectRoleComparison independentStandalone independentProjects independentEnumerable;
      };
      packages.aarch64-darwin = macosPackages // { default = macosArm64Compiler; };
      packages.${system} = macosPackages // {
        math-libc-example = mathLibcExample;
        default = labeledCompiler;
        mix-compiler = mixCompilerFor true;
        independent = independentCompilerFor true;
        unit-tests = unitTests;
        frontend-pcre2 = frontendPcre2;
        prime-job-worker = primeJobWorker;
        rust-crate-archive = rustCrateArchive;
        rust-crate-example = rustCrateExample;
        path-export = pathExport;
        inherit m0;
        hello = applications.hello;
        host-check = hostCheck;
        stdlib-pending-probe = stdlibPendingProbe;
        windows-host-check = windowsHostCheck;
        windows-arm64-wine-check = windowsArm64WineCheck;
        bench = benchmark;
        bench-http = httpBenchmark;
        phoenix-generated-source = phoenixAcceptance.source;
        phoenix-generator = phoenixAcceptance.generator;
        phoenix-dependencies = phoenixAcceptance.dependencies;
        phoenix-beam-check = phoenixAcceptance.beamCheck;
        phoenix-reference = phoenixAcceptance.reference;
        phoenix-native-probe = phoenixNative.probe;
        phoenix-actor-probe = phoenixNative.actorProbe;
        phoenix-rust-actor-probe = phoenixNative.rustActorProbe;
        phoenix-native-inventory = phoenixNative.inventory;
        release-check = releaseCheck;
        cross-application-probes = crossApplications;
        compiler-linux-arm64 = arm64Compiler;
        compiler-mswin-amd64 = windowsAmd64Compiler;
        compiler-mswin-arm64 = windowsArm64Compiler;
        compiler-mswin-arm64-wine-check = windowsArm64CompilerWineCheck;
        rust-mswin-amd64 = windowsAmd64Rust;
        rust-mswin-arm64 = windowsArm64Rust;
        sdk-mswin-amd64 = windowsAmd64Sdk;
        sdk-mswin-amd64-archive = sdkArchive pkgs "mswin-amd64" windowsAmd64Sdk;
        sdk-mswin-amd64-gnu-source-materials = windowsAmd64GnuSources;
        binutils-mswin-amd64-source-probe = windowsAmd64SourceBinutils;
        sdk-mswin-amd64-source-built-binutils-check = windowsCompare "binutils" windowsAmd64SourceBinutilsCheck false;
        sdk-mswin-amd64-wine-check = windowsSdkComparison;
        compiler = windowsAmd64Compiler;
        inherit elixir;
        pcre2 = windowsRegex;
        validator = validatorFor windowsRegex;
        ryu = cRuntime.buildFloatShort pkgs.pkgsCross.mingw-msvcrt-x86_64;
        compiler-mswin-amd64-wine-check = windowsAmd64WineCheck "compiler" windowsAmd64Compiler;
        frontend-mswin-amd64-wine-check = windowsReference;
        compiler-wasi = wasiCompilerBundle;
        wasi-compiler-probe = wasiCompilerProbe;
        application-notices = applicationNotices;
        compiler-notices = compilerNotices;
        sdk-linux-amd64 = sdkLinuxAmd64;
        sdk-linux-arm64 = sdkLinuxArm64;
        sdk-linux-arm64-archive = sdkLinuxArm64Archive;
        sdk-linux-arm64-host-check = sdkLinuxArm64HostCheck;
        sdk-linux-arm64-system-check = sdkLinuxArm64SystemCheck;
        sdk-linux-arm64-hardware-check = sdkLinuxArm64HardwareCheck;
        sdk-linux-amd64-archive = sdkLinuxAmd64Archive;
        sdk-linux-amd64-gnu-sources = sdkGnu.correspondingSources;
        sdk-linux-arm64-gnu-sources = arm64Gnu.correspondingSources;
        sdk-linux-amd64-gnu-host-check = sdkLinuxAmd64GnuHostCheck;
        sdk-linux-amd64-host-check = sdkLinuxAmd64HostCheck;
      };
      checks.aarch64-darwin = {
        frontend = macosPortableFrontendCheck;
        sdk = macosSdkCheck;
        sdk-link = macosSdkLinkCheck;
      };
      checks.${system} = {
        # The push matrix runs on Linux. Both inputs require a physical
        # Apple ARM64 builder, including hardware acceleration for Linux.
        arm64SdkExecution = pkgs.runCommand "exnative-arm64-sdk-execution" {
          nativeBuildInputs = [ rust pkgs.jq elixir ];
          CATALOG = ./crates/exnative-cli/src/analysis/capability/catalog.rs;
          ERL_FLAGS = "+S 2:2";
          LANG = "C.UTF-8";
        } ''
          grep -Fx 'shared JIT matched' ${macosSdkLinkCheck}/jit.native.txt
          diff -u ${macosSdkCheck}/captured-literal.txt ${macosSdkLinkCheck}/captured-literal.txt
          grep -Fx 'café!' ${macosArm64App.developmentCheck}
          grep -Fx 'TLS 1.2 and 1.3 verified hostname, ALPN and data' ${macosSdkLinkCheck}/tls-loopback.txt
          grep -Fx 'TLS 1.2 and 1.3 verified hostname, ALPN and data' ${sdkLinuxArm64HardwareCheck}
          grep -Fx 'EXN_ARM64_SYSTEM_PROBE_PASSED' ${sdkLinuxArm64HardwareCheck}
          grep -Fx EXN_ARM64_GNU_JIT_PASSED ${sdkLinuxArm64HardwareCheck}
          XDG_CACHE_HOME="$PWD/cache" ${pkgs.wasmtime}/bin/wasmtime run ${sdkLinuxArm64HardwareCheck.wasm} café🍊 > result
          printf 'true\n1.25\n' | diff -u - result
          rustc --edition=2024 --crate-name catalog -D warnings ${./tests/m1/capability-catalog.rs} -o catalog
          mkdir "$out" reference
          ./catalog > "$out/names"
          for input in missing present; do
            elixir -r ${./tests/m1/sdk-capabilities.ex} -e 'SdkCapabilities.main()' -- "$input" > "reference/$input"
          done
          bash ${./tests/m1/check-capability-reports.sh} ${./tests/m1/arm64-capabilities.sh} \
            "$out/names" reference ${sdkLinuxArm64HardwareCheck.capabilities} ${macosSdkLinkCheck}/capabilities \
            ${./tests/m1/arm64-coverage-pending.txt} > "$out/sdk-capabilities.tsv"
          bash ${./tests/m1/check-arm64-applications.sh} ${arm64ApplicationCatalog} \
            ${./tests/m1/arm64-applications-pending.txt} \
            ${sdkLinuxArm64HardwareCheck.capabilities} ${macosSdkLinkCheck}/capabilities \
            > "$out/arm64-applications.tsv"
        '';
        inherit binaryBasicsEvidence binaryStringEvidence compiledBinaryPatternEvidence unicodeNormalizationEvidence;
        inherit stringUnicodeEvidence stringRangeSliceEvidence stringUtf8Evidence;
        inherit unicodeConversionEvidence;
        inherit filenameEvidence findExecutableEvidence workingDirectoryEvidence;
        inherit pathWildcardEvidence safeRelativePathEvidence pathAbsnameEvidence pathLexicalEvidence;
        inherit pathSurfaceEvidence pathChardataEvidence pathArgumentEvidence unicodeRescueEvidence;
        inherit readFileEvidence listDirectoryEvidence osEnvironmentEvidence fileErrorsEvidence;
        inherit filesystemMutationEvidence;
        inherit writeFileEvidence;
        inherit fileLinksEvidence;
        inherit changeDirectoryEvidence;
        inherit fileTypeEvidence;
        inherit copyFileEvidence;
        inherit renameFileEvidence;
        inherit systemHomeEvidence;
        inherit malformedGraphemeEvidence;
        inherit jaroSimilarityEvidence;
        inherit unicodeCodepointEvidence;
        inherit unicodeFlatCodepointEvidence;
        inherit unicodeGraphemeEvidence unicodeEmojiGraphemeEvidence unicodeGraphemeRuleEvidence;
        inherit unicodeTitlecaseEvidence unicodeCaseContextEvidence;
        inherit stringCapitalizeEvidence;
        inherit binaryDeviceEvidence ioWriteEvidence stringEdgesEvidence nestedCodepointEvidence nestedGraphemeEvidence erlangStringLengthEvidence improperGraphemeEvidence erlangMatchErrorEvidence;
        inherit processDictionarySnapshotEvidence;
        inherit stringCharacterTraitsEvidence stringPaddingEvidence stringBagDistanceEvidence stringWhitespaceEvidence stringCaseModesEvidence stringRegexIntegerEvidence;
        inherit regexPatternInspectionEvidence mapIteratorEvidence dynamicStructEvidence pureActorExceptionEvidence functionMfaEvidence;
        inherit posixTimeEvidence calendarUnixEvidence localCalendarEvidence systemTimeNormalizationEvidence erlangTimeOffsetEvidence;
        inherit erlangClockArgumentsEvidence;
        inherit dateTimeFromNaiveEvidence dateTimeConstructionEvidence;
        inherit calendarConfigurationEvidence;
        inherit configuredDateTimeEvidence calendarISODaysEvidence calendarCompatibilityEvidence;
        inherit nonISODateTimeEvidence dateTimeUnixEvidence dateTimeUtcNowEvidence dateTimeShiftZoneEvidence dateTimeNowEvidence;
        inherit dateTimeComparisonEvidence calendarFixedUnitsEvidence naiveTimeAddEvidence dateTimeAddFormatEvidence;
        inherit timeFractionOperationsEvidence naiveTimeComparisonEvidence calendarDayBoundariesEvidence;
        inherit dateGregorianOperationsEvidence;
        inherit calendarISOTextEvidence;
        inherit dateTimeISOTextEvidence;
        inherit dateTimeISOOutputEvidence;
        inherit calendarISOIodataEvidence;
        inherit gregorianEpochEvidence;
        inherit calendarErlangTuplesEvidence;
        inherit naiveErlangTuplesEvidence;
        inherit calendarUTCProjectionsEvidence calendarDatePartsEvidence calendarDurationParsingEvidence;
        inherit calendarISOShiftsEvidence;
        inherit calendarDurationInputsEvidence;
        inherit calendarPublicShiftsEvidence;
        inherit calendarDateRangeEvidence;
        inherit calendarStrftimeEvidence rawFileEvidence cookedFileEvidence actorExceptionMessageEvidence dynamicFileModesEvidence publicFileOpenEvidence rawFileAliasEvidence fileDescriptorInspectionEvidence fileStreamEvidence;
        inherit fileInfoEvidence fileStreamCountEvidence;
        inherit stdlibInventory elixirStdlibInventory;
        inherit processAliasEvidence;
        inherit processMonitorEvidence;
        inherit staticApplyEvidence;
        inherit runtimeCodeEvidence;
        inherit binaryReplaceEvidence stringSplitterEvidence stringSplitOptionsEvidence;
        inherit processInfoEvidence actorMapKeysEvidence;
        inherit processSpawnEvidence;
        inherit uniqueIntegerEvidence;
        inherit binaryAtomEvidence;
        inherit strictFloatEvidence;
        inherit unicodeImproperEvidence;
        inherit tupleUpdateEvidence;
        inherit systemInformationEvidence;
        inherit operatingSystemClockEvidence;
        inherit operatingSystemProcessIdEvidence;
        inherit localNodeEvidence;
        inherit iodataEvidence;
        inherit portableTermHashEvidence;
        inherit etsTablesEvidence;
        inherit registryUniqueEvidence registryStartupEvidence;
        inherit registryDuplicateEvidence registryKeyPartitionEvidence;
        inherit taskLifecycleEvidence taskStartContextEvidence taskAwaitEvidence taskYieldIgnoreEvidence standardInputEvidence binaryInputEvidence ioOptionsEvidence ioStreamEvidence;
        inherit registryListenersEvidence;
        inherit registryLockEvidence registryTypedLockEvidence;
        inherit processTimerEvidence;
        inherit stdlibBase stdlibMapSet stdlibOptionParser stdlibRange stdlibVersion;
        inherit tlsPolicy suiteOrchestration projectLoading erlangTranslation storedOtpTranslations storedStdlib erlangNative stdlibDifferential stdlibNative stdlibNativeCoverage cliPreference portableMath coreMathPort;
        phoenixBeam = phoenixAcceptance.beamCheck;
        inherit parserOracle parserComparison parserScriptCorpus parserAliases parserAliasJoin parserMutations parserNormalization parserTokenText parserExnParse parserEnumeration parserReductions parserTokenizerCoverage parserTables expanderOracle expanderComparison evaluatorComparison independentFrontend unicodeTables upstreamNotices;
        inherit frontendParser projectScheduler m0 m1 m2Numeric m2Values m2Math m3Case m4Tail m5FixedSegments m6Comprehensions m7Pruning m8Mailbox m8Actors m8ActorTransfers inPlaceUpdates binaryPieces largeMaps equalMaps m9Processes m10Supervision etf ffi snippets upstream portableBuilds crossApplications arm64CompilerProbe sdkLinuxAmd64 actorNetworking wasiCompilerProbe;
        windowsCompiler = windowsAmd64WineCheck "compiler" windowsAmd64Compiler;
        windowsFrontend = windowsReference;
        windowsSdk = windowsSdkComparison;
      };
    };
      build = preference: buildWith { inherit preference; };
      defaultConfiguration = build "";
      safeConfiguration = build "safe";
      contentAddressedConfiguration = buildWith { preference = ""; contentAddressedPrograms = true; };
      contentAddressedSafeConfiguration = buildWith { preference = "safe"; contentAddressedPrograms = true; };
      prefixed = nixpkgs.lib.mapAttrs' (name: check: nixpkgs.lib.nameValuePair "preferSafe-${name}" check);
      # Every check once as configured (each pair on its measured default) and
      # once with the compiler preferring the safe side of every pair.
      linuxChecks = defaultConfiguration.checks.x86_64-linux
        // prefixed safeConfiguration.checks.x86_64-linux;
      # Every check runs when ./test and the push gate build the checks in
      # .push-checks: it is declared there, or a declared check builds it as
      # an input (its derivation is in the closure of the declared
      # derivations). The build walks the .drv files themselves, which are
      # its inputs, so nothing is built; exportReferencesGraph would add
      # every derivation's outputs. Every declared name is a check, and this
      # one is declared. CI builds the checks .mechatron-prime/targets names,
      # so that list must be .push-checks byte for byte, as ./test requires
      # before it builds anything.
      declaredChecks =
        let
          lib = nixpkgs.lib;
          pkgs = import nixpkgs { system = "x86_64-linux"; overlays = [ rust-overlay.overlays.default ]; };
          prefix = "checks.x86_64-linux.";
          lines = lib.splitString "\n" (builtins.readFile ./.push-checks);
          declared = map (lib.removePrefix prefix) (lib.filter (lib.hasPrefix prefix) lines);
          others = lib.filter (name: name != "declaredChecks") declared;
          unknown = lib.filter (name: !(linuxChecks ? ${name})) others;
          undeclared = lib.filter (name: !(lib.elem name declared)) (lib.attrNames linuxChecks);
          # The reference must be independent of the runtime preference.
          # Each evidence build still runs its own native program.
          verifyReference = name:
            let
              default = defaultConfiguration.checks.x86_64-linux.${name} or {};
              safe = safeConfiguration.checks.x86_64-linux.${name} or {};
            in if !(default ? reference || safe ? reference) then true
               else if !(default ? reference && safe ? reference) then
                 throw "${name} has a reference in only one configuration"
               else if default.reference.drvPath != safe.reference.drvPath then
                 throw "${name} builds different references for each runtime preference"
               else if default.drvPath == safe.drvPath then
                 throw "${name} must compare each runtime preference separately"
               else true;
          names = lib.unique (map (lib.removePrefix "preferSafe-") (lib.attrNames linuxChecks));
          drv = name: builtins.unsafeDiscardOutputDependency linuxChecks.${name}.drvPath;
          roots = pkgs.writeText "exnative-declared-check-derivations"
            (lib.concatMapStrings (name: "${drv name}\n") (lib.filter (name: linuxChecks ? ${name}) others));
        in assert builtins.all verifyReference names;
        pkgs.runCommand "exnative-declared-checks" {
          inherit roots;
          selfDeclared = if lib.elem "declaredChecks" declared then "yes" else "no";
          unknown = lib.concatStringsSep " " unknown;
          undeclared = lib.concatMapStrings
            (name: "${name} ${builtins.unsafeDiscardStringContext linuxChecks.${name}.drvPath}\n") undeclared;
          passAsFile = [ "undeclared" ];
        } ''
          status=0
          if test "$selfDeclared" != yes; then
            echo "declared checks: declaredChecks itself is not in .push-checks" >&2
            status=1
          fi
          if ! cmp -s ${./.push-checks} ${./.mechatron-prime/targets}; then
            diff -u ${./.push-checks} ${./.mechatron-prime/targets} >&2 || true
            echo "declared checks: .mechatron-prime/targets, the checks CI builds, differs from .push-checks" >&2
            status=1
          fi
          for name in $unknown; do
            echo "declared checks: .push-checks names $name, which is not a check" >&2
            status=1
          done
          bash ${./nix/derivation-closure.sh} "$roots" > closure
          bash ${./nix/generated-inputs.sh} closure ${./nix/derivation-closure.sh} \
            ${builtins.unsafeDiscardStringContext defaultConfiguration.stockControl} \
            ${builtins.unsafeDiscardStringContext safeConfiguration.stockControl}
          covered=0
          while read -r name path; do
            if grep -qxF "$path" closure; then
              covered=$((covered + 1))
            else
              echo "declared checks: $name is neither in .push-checks nor an input of a check that is" >&2
              status=1
            fi
          done < "$undeclaredPath"
          echo "$(wc -l < closure) derivations reached; $covered undeclared checks covered as inputs" | tee "$out"
          exit "$status"
        '';
    in removeAttrs defaultConfiguration [ "independentCheckDerivations" "stockControl" ] // {
      checks = defaultConfiguration.checks // {
        x86_64-linux = linuxChecks // { inherit declaredChecks; };
      };
      # The checks of both configurations, named as in checks, with every
      # program's generated Rust content-addressed, for measuring early cutoff
      # over every program (docs/plan_context/suite-time.md). Outside checks:
      # evaluating it needs the ca-derivations feature, and only its programs
      # are built, never these checks.
      legacyPackages = defaultConfiguration.legacyPackages // {
        x86_64-linux = defaultConfiguration.legacyPackages.x86_64-linux // {
          caAll = contentAddressedConfiguration.checks.x86_64-linux
            // prefixed contentAddressedSafeConfiguration.checks.x86_64-linux;
        };
      };
    };
}
