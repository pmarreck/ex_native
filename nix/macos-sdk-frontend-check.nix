{ pkgs, portableOtp, elixirVersion, erlangVersion, stockSentinel }:
let
  source = ../tests/m1/macos-arm64-macro.ex;
in
pkgs.runCommand "exnative-portable-macos-frontend-check" {
  nativeBuildInputs = [ pkgs.cctools ];
  allowSubstitutes = false;
  allowedReferences = [ ];
} ''
  test "$(uname -s -m)" = 'Darwin arm64'
  root="$PWD/moved Elixir SDK"
  mkdir -p "$out" "$root" home
  cp -pR ${portableOtp}/. "$root/"
  cp -p ${source} macro.ex
  test -x "$root/erlang/bin/erl"
  test -x "$root/elixir/bin/elixir"
  env -i PATH=/usr/bin:/bin HOME="$PWD/home" LANG=en_US.UTF-8 \
    PORTABLE_OTP_ROOT="$root/erlang" ERL_FLAGS='+S 2:2' ERL_CRASH_DUMP_SECONDS=0 \
    "$root/elixir/bin/elixir" -r macro.ex -e \
      'NativePortableGreeting.main()
       IO.puts(System.version())
       root = :code.root_dir() |> List.to_string()
       true = Path.expand(root) == System.fetch_env!("PORTABLE_OTP_ROOT")
       release = :erlang.system_info(:otp_release) |> List.to_string()
       IO.puts(File.read!(Path.join([root, "releases", release, "OTP_VERSION"])) |> String.trim())
       IO.puts(:erlang.system_info(:system_architecture))
       [{_, _, crypto}] = :crypto.info_lib()
       IO.puts(crypto)' > "$out/runtime.txt"
  text='café🍊'
  hash=$(printf '%s' "$text" | sha256sum)
  printf '%s|%s\n' "$text" "''${hash%% *}" > expected
  printf '%s\n' '${elixirVersion}' '${erlangVersion}' >> expected
  sed -n '1,3p' "$out/runtime.txt" | diff -u expected -
  grep -E '^aarch64-apple-darwin' "$out/runtime.txt"
  grep -E '^OpenSSL 3\.5\.9' "$out/runtime.txt"
  if test -r '${builtins.unsafeDiscardStringContext stockSentinel}'; then
    printf '%s\n' 'stock store path remains visible to the native probe' > "$out/isolation.txt"
  else
    printf '%s\n' 'unlisted stock runtime is inaccessible to the native probe' > "$out/isolation.txt"
  fi
  for pattern in 'erlang/erts-*/bin/beam.smp' 'erlang/lib/crypto-*/priv/lib/crypto.so'; do
    files=("$root"/$pattern)
    (( ''${#files[@]} == 1 ))
    binary="''${files[0]}"
    /usr/bin/codesign --verify --strict "$binary"
    otool -L "$binary" | tail -n +2 > "$out/''${binary##*/}.dylibs.txt"
  done
''
