{ pkgs }:
let
  glibcVersion = "2.36-9+deb12u14";
  gccVersion = "12.2.0-14+deb12u1";
  archives = pool: files: pkgs.lib.mapAttrs (name: sha256: pkgs.fetchurl {
    url = "https://deb.debian.org/debian/pool/main/${pool}/${name}";
    inherit sha256;
  }) files;
  glibc = archives "g/glibc" {
    "glibc_${glibcVersion}.dsc" = "cfe1f0b8dc1fa211ce5a45b3725cc38b29f88667f1140ebdca6de35cf9c6f1fd";
    "glibc_${glibcVersion}.debian.tar.xz" = "cf4ac9cd98185452cae3ef34e2e4ee12753e3d93fd0c62c61396d4a47eec902f";
    "glibc_2.36.orig.tar.xz" = "a543c02070d46ccaf866957efd13f10c924daa74c86a90a0254db09a92a708ee";
  };
  gcc = archives "g/gcc-12" {
    "gcc-12_${gccVersion}.dsc" = "3aed0b189189c744dc9f4b74798a51d3e512ea85e492568db788a927c88e20ba";
    "gcc-12_${gccVersion}.debian.tar.xz" = "59f7f7763a0c355e3f27ff9e7ac80d06382b29939361a87e7b139226bfe7402e";
    "gcc-12_12.2.0.orig.tar.gz" = "b8298be16aeeb96a889c6afed0a8e2241b47452e89cc81fe65ea849d5c740fcb";
  };
  install = project: packages: pkgs.lib.concatStringsSep "\n" (pkgs.lib.mapAttrsToList (name: archive:
    ''install -Dm644 ${archive} "$out/${project}/${name}"''
  ) packages);
in {
  inherit glibcVersion gccVersion glibc gcc;
  correspondingSources = pkgs.runCommand "exnative-sdk-gnu-corresponding-sources" { allowedReferences = [ ]; } ''
    ${install "glibc" glibc}
    ${install "gcc" gcc}
  '';
}
