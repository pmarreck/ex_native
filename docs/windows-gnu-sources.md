# Windows AMD64 GNU source materials

The source materials supplement the Windows SDK's Rust GNU distribution.
`evidence/binary-origins.tsv` maps each staged GNU tool, runtime DLL, static
or import library, and CRT startup object to the exact same bytes in the
supplier's MinGW release archive. The Rust CI mirror and the supplier's
release asset have the same pinned SHA-256. [Rust CI download recipe](https://github.com/rust-lang/rust/blob/5f4effd579500175af844241eb179e756190f1e7/src/ci/scripts/install-mingw.sh) [Supplier release](https://github.com/niXman/mingw-builds-binaries/releases/tag/14.2.0-rt_v12-rev2)

The supplier embeds compiler options, versions, source URLs, and patch
ordering in `evidence/upstream-build-info.txt`. The bundle preserves the
pinned upstream archives, the historical producer recipe, the ordered patch
files, and the supplier's notices. `evidence/patch-associations.tsv`
records the patch hashes, order, and strip levels after applying them to
the pinned sources. `SHA256SUMS` covers the bundle.

The supplier workflow fetched the producer recipe by mutable branch name.
The candidate recipe commit, `24c3b8b43fe9d9602041fa165d5ad0038b103c89`,
matches the historical branch and the shipped GCC's embedded configure
flag. The build record repeats the ISL version and URL for the MinGW
headers, CRT, and Winpthreads. The recipe instead selects the official
SourceForge `v12.x` branch. The dated history identifies
`d06a9560188fe468c183127f6f5a1e5202bb3ca3` as the candidate source revision.
The pinned GitHub mirror archive matches that SourceForge Git tree. These
associations are reconstructed from the available evidence. Supplier
attestation for the exact commits fetched by the release job remains open.
[Producer workflow](https://github.com/niXman/mingw-builds-binaries/blob/af38076dbb6181f5b07537039921720931b620df/.github/workflows/build.yml) [Historical producer recipe](https://github.com/niXman/mingw-builds/tree/24c3b8b43fe9d9602041fa165d5ad0038b103c89) [Official MinGW source](https://sourceforge.net/p/mingw-w64/mingw-w64/ci/d06a9560188fe468c183127f6f5a1e5202bb3ca3/tree/)

```bash
nix build .#sdk-mswin-amd64-gnu-source-materials
```

The source-built Binutils probe uses the pinned GNU 2.44 archive and the
flake's pinned MinGW cross toolchain to build AMD64 Windows `ld.exe` and
`dlltool.exe`. Its Wine check installs both tools into a disposable copy
of the Windows SDK and exercises the offline application build. That
fixture still uses the qualified SDK's Rust and CRT payload.

```bash
nix build .#binutils-mswin-amd64-source-probe
nix build .#sdk-mswin-amd64-source-built-binutils-check
```
