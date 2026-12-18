{ pkgs, sdk, binutils, compilerNotices }:
pkgs.runCommand "exnative-mswin-amd64-source-built-binutils-check" {
  nativeBuildInputs = [ pkgs.wine64Packages.minimal pkgs.llvmPackages.llvm ];
  allowedReferences = [ ];
  EXN_COMPILER_NOTICES = compilerNotices;
  EXN_PROGRESS_LIMIT = ../tests/progress-limit.sh;
  EXN_CLI_HELPERS = ../tests/cli-helpers.sh;
} ''
  set -euo pipefail
  candidate="$PWD/source-built-binutils-sdk"
  mkdir "$candidate"
  cp -R --no-preserve=mode ${sdk}/. "$candidate/"
  tools="$candidate/lib/exnative/rust/lib/rustlib/x86_64-pc-windows-gnu/bin/self-contained"
  for tool in ld.exe dlltool.exe; do
    if cmp -s "${binutils}/bin/$tool" "$tools/$tool"; then
      printf 'Expected the independently built %s to differ from the producer binary.\n' "$tool" >&2
      exit 1
    fi
    install -m755 "${binutils}/bin/$tool" "$tools/$tool"
  done
  source ${../tests/m1/check-windows-host.sh} sdk "$candidate" "$out" \
    ${../tests/m1/windows-host-macro.ex} ${../tests/m1/windows-sdk-app.ex}
  run_windows "''${win_ld%ld.exe}dlltool.exe" --version |
    tr -d '\r' > "$out/dlltool.txt"
  grep -E '^GNU .*dlltool.*2\.44$' "$out/dlltool.txt"
  timeout 5m wineserver -w
''
