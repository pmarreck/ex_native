{ pkgs, builder, bigintVendor, tlsVendor, independentCompiler, independentGeneratedRust, elixir, erlang }:
let
  project = ../tests/tls/startup;
  build = entry: builder {
    tls = true;
    release = false;
    cargoVendor = bigintVendor;
    actorVendor = tlsVendor;
    src = independentGeneratedRust "tls-startup-${entry}" {
      nativeBuildInputs = [ independentCompiler ];
    } ''
      exn emit-rust ${project} --actor --entry Service.${entry}/0 --out-dir "$out"
    '';
  };
  native = build "main";
  refused = build "unsupported";
  reference = pkgs.runCommand "exnative-tls-startup-reference" {
    nativeBuildInputs = [ elixir erlang ];
    ERL_FLAGS = "+S 2:2 +SDcpu 1 +SDio 1 +fnu";
    MIX_ENV = "prod";
  } ''
    cp -r --no-preserve=mode,ownership ${project} project
    cd project
    mix compile
    mix run --no-start --no-compile -e 'Logger.configure(level: :error); Service.main()' > "$out"
    printf '%s\n' 'TLS ready' 'TLS restarted' > expected
    diff -u expected "$out"
  '';
in pkgs.runCommand "exnative-tls-startup" {
  nativeBuildInputs = [ pkgs.binutils ];
} ''
  readelf -d ${native} > dynamic.txt
  if grep NEEDED dynamic.txt; then exit 1; fi
  for workers in 1 4; do
    timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${native} > actual
    diff -u ${reference} actual
    timeout 120 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" ${refused} > actual
    printf '%s\n' 'unsupported setting rejected' | diff -u - actual
  done
  touch "$out"
''
