{ pkgs, crossMuslArm64 }:
crossMuslArm64.beamMinimal28Packages.erlang.overrideAttrs (old: {
  nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.beamMinimal28Packages.erlang ];
  ERL_FLAGS = "+S 4:4";
  # The cross compiler and explicit OpenSSL paths come from Nix inputs.
  # OTP requires a nonempty root before it considers those SSL paths.
  erl_xcomp_sysroot = "/";
  configureFlags = old.configureFlags ++ [ "--with-ssl-rpath=no" ];
  installTargets = [ "install" ];
  postPatch = (old.postPatch or "") + ''
    patchShebangs --build erts/emulator/utils/find_cross_ycf
  '';
  postConfigure = (old.postConfigure or "") + ''
    for app in crypto ssl ssh; do
      if [[ -f lib/$app/SKIP ]]; then
        cat "lib/$app/SKIP" >&2
        exit 1
      fi
    done
  '';
})
