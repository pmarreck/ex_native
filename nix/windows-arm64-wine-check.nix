{ pkgs, compiler, beam, windowsRust, windowsArm64Rust, allocatorSource, guest, hostCompiler ? null }:
let
  hostProbe = hostCompiler != null;
  fixture = ../tests/m1/cross-target.ex;
  wine = guest.wine64Packages.minimal;
  closure = pkgs.closureInfo { rootPaths = [ wine ]; };
  generated = pkgs.runCommand "exnative-generated-windows-arm64-guest" {
    nativeBuildInputs = [ compiler ];
    ERL_FLAGS = "+S 2:2";
    ERL_CRASH_DUMP_SECONDS = "0";
    LANG = "C.UTF-8";
  } ''
    cp -- ${fixture} cross-target.ex
    exn emit-rust cross-target.ex --native --out-dir "$out"
  '';
  application = (import ./application.nix {
    inherit pkgs allocatorSource;
    rust = windowsRust;
  }) { src = generated; windows = "mswin-arm64"; };
  executable = if hostProbe then "${hostCompiler}/bin/exn.exe" else application;
in pkgs.runCommand "exnative-mswin-arm64-${pkgs.lib.optionalString hostProbe "compiler-"}wine-check" {
  nativeBuildInputs = [ pkgs.qemu pkgs.cpio pkgs.gzip pkgs.llvmPackages.llvm ]
    ++ pkgs.lib.optionals (!hostProbe) [ beam.elixir_1_20 beam.erlang ];
  allowedReferences = [ ];
  ERL_FLAGS = "+S 2:2";
  ERL_CRASH_DUMP_SECONDS = "0";
  LANG = "C.UTF-8";
} (''
  set -euo pipefail
  mkdir -p root/{bin,dev,fixtures,home,nix/store,proc,sys,tmp} pe-evidence
  bash ${../tests/m1/check-windows-pe.sh} ${executable} pe-evidence arm64
  while IFS= read -r path; do
    cp -a -- "$path" root/nix/store/
  done < ${closure}/store-paths
  printf '%s\n' "${wine}" > root/fixtures/wine-root
  install -m755 ${pkgs.pkgsCross.aarch64-multiplatform.pkgsStatic.busybox}/bin/busybox root/bin/busybox
  ${pkgs.pkgsStatic.busybox}/bin/busybox --list | while IFS= read -r tool; do
    test "$tool" = busybox || ln -s busybox "root/bin/$tool"
  done
  install -m755 ${../tests/m1/windows-arm64-guest-init.sh} root/init
  install -m644 ${executable} root/fixtures/probe.exe
'' + (if hostProbe then ''
  printf '%s\n' compiler > root/fixtures/test-mode
'' else ''
  printf '%s\n' application > root/fixtures/test-mode
  cp -a -- ${windowsArm64Rust} root/fixtures/rust
  mkdir -p root/fixtures/project
  tar -cf - --mode=u+rwX -C ${generated} . | tar -xf - -C root/fixtures/project
  elixir -r ${fixture} -e 'NativeCrossTarget.main()' -- --probe > root/fixtures/flag.expected
  elixir -r ${fixture} -e 'NativeCrossTarget.main()' -- 'display café🍊' > root/fixtures/unicode.expected
'') + ''
  (cd root; find . -print0 | LC_ALL=C sort -z | cpio --null --create --format=newc --owner=0:0 --quiet | gzip -1) > guest.cpio.gz
  timeout 600s qemu-system-aarch64 -no-reboot -nodefaults -machine virt -cpu max -smp 4 -m ${if hostProbe then "4096" else "4608"} \
    -monitor none -serial stdio -display none -nic none -kernel ${guest.linuxPackages.kernel}/Image \
    -initrd guest.cpio.gz -append 'console=ttyAMA0 rdinit=/init panic=1 loglevel=4' 2>&1 |
    tr -d '\r' | tee guest.log
'' + (if hostProbe then ''
  mkdir -p "$out"
  grep -Fx EXN_WINDOWS_ARM64_COMPILER_PROBE_PASSED guest.log > "$out/result.txt"
  for field in about help version wine; do
    awk -v begin="EXN_''${field}_BEGIN" -v end="EXN_''${field}_END" \
      '$0 == begin {inside=1; next} $0 == end {inside=0; seen=1; next} inside {print} END {if (!seen) exit 1}' \
      guest.log > "$out/$field.txt"
    test -s "$out/$field.txt"
  done
'' else ''
  grep -Fx EXN_WINDOWS_ARM64_HOSTED_BUILD_PASSED guest.log
  grep -Fx EXN_WINDOWS_ARM64_WINE_PROBE_PASSED guest.log > "$out"
''))
