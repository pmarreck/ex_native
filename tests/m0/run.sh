#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
root=$2
out=$3
vendor=$4
fixtures=$root/tests/m0
target=x86_64-unknown-linux-musl
link_flags=(-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes)
profile=$'\n[profile.release]\nopt-level = "s"\nlto = "fat"\ncodegen-units = 1\npanic = "abort"\nstrip = "symbols"\n'

# shellcheck source=tests/m0/release.sh
source "$fixtures/release.sh" || exit
setup m0
private=$work/private
mkdir -m 700 -- "$private" "$private"/{config,data,state,cache,runtime} || exit
mkdir -p -- "$out/bin" "$out/share/exnative-m0" || exit
test_env+=(LC_ALL=C.UTF-8 HOME="$private" CARGO_HOME="$private/cargo" \
    XDG_CONFIG_HOME="$private/config" XDG_DATA_HOME="$private/data" \
    XDG_STATE_HOME="$private/state" XDG_CACHE_HOME="$private/cache" XDG_RUNTIME_DIR="$private/runtime")

release_guard() {
    check_matrix "$root" no || die 'invalid release matrix'
    mkdir -p release-guard/docs || exit
    cp "$root/docs/ExNative-SPEC.md" release-guard/docs/ || exit
    local matrix=release-guard/docs/compatibility.md
    awk -F '|' '/^\|[ \t]*[RG][0-9][0-9][ \t]*\|/ { $3 = " verified " } { print }' OFS='|' \
        "$root/docs/compatibility.md" >complete-matrix || exit
    cp complete-matrix "$matrix" || exit
    check_matrix release-guard yes || die 'guard rejected a complete matrix'
    sed '/^| R12 |/s/| verified |/| implemented |/' complete-matrix >"$matrix" || exit
    local status=0
    check_matrix release-guard yes 2>"$stderr" || status=$?
    [[ $status == 1 ]] || die 'guard accepted an incomplete matrix'
    expect_bytes "$stderr" $'Version 1 is incomplete. Unverified rows: R12\n'
    local mutation
    for mutation in delete duplicate wrap; do
        case $mutation in
            delete) sed '/^| R12 |/d' complete-matrix >"$matrix" || exit ;;
            duplicate) sed '/^| R12 |/p' complete-matrix >"$matrix" || exit ;;
            wrap) sed '/^| R12 |/s/| verified |/|\nverified |/' complete-matrix >"$matrix" || exit ;;
        esac
        status=0
        check_matrix release-guard no 2>"$stderr" || status=$?
        [[ $status == 2 ]] || die "guard accepted the $mutation mutation"
        expect_bytes "$stderr" $'Version-1 matrix must have one valid status per specification ID\n'
    done
}

tail_probes() {
    local binary name optimization measurement mode transfers checksum span other subtotal
    local -a rustc=(rustc --edition=2024 --target "$target" "${link_flags[@]}")
    local status=0
    env -i "${test_env[@]}" timeout "${test_backstop:-10m}" "${rustc[@]}" \
        "$fixtures/tail-incompatible.rs" --emit=metadata -o bad.rmeta >"$stdout" 2>"$stderr" || status=$?
    (( status != 0 && status != 124 )) || die 'incompatible tail call did not fail as expected'
    if ! grep -Fq become "$stderr" || ! grep -Fq signature "$stderr"; then
        die 'missing tail signature diagnostic'
    fi
    sed "s|$fixtures|tests/m0|g" "$stderr" >tail-rejected || exit
    for name in debug release; do
        binary=$work/tail-$name
        optimization=0
        if [[ $name == release ]]; then optimization=3; fi
        run 0 "${rustc[@]}" "$fixtures/tail.rs" -C "opt-level=$optimization" \
            -C panic=unwind "--emit=link=$binary,llvm-ir=$binary.ll"
        for mode in odd even; do
            grep -Eq "musttail call[^@]*@.*tail[0-9]+$mode" "$binary.ll" ||
                die "$name has no LLVM musttail call to $mode"
        done
        transfers=10000001
        subtotal=$((2 * transfers - transfers % 2))
        for mode in become dispatcher; do
            run 0 "$binary" "$mode" "$transfers"
            read -r checksum span other <"$stdout" || die 'missing tail measurements'
            if [[ $checksum != "$subtotal" || ! $span =~ ^[0-9]+$ || -n $other ]] || ((span > 2048)); then
                die "$name/$mode: invalid checksum or stack span"
            fi
            jq -n --argjson transfers "$transfers" --argjson checksum "$checksum" --argjson stack_span "$span" \
                '{ $transfers, $checksum, $stack_span }' >"$name-$mode.json" || exit
        done
        local -a spans=()
        for measurement in 16 64; do
            run 0 "$binary" ordinary "$measurement"
            read -r checksum span other <"$stdout" || die 'missing ordinary stack measurement'
            [[ $checksum == "$((measurement * (measurement + 1) / 2))" &&
                $span =~ ^[0-9]+$ && -z $other ]] || die "$name: invalid non-tail stack control"
            spans+=("$span")
        done
        ((spans[0] > 0 && spans[1] > 2 * spans[0])) || die "$name: non-tail stack did not grow"
        jq -n --slurpfile become "$name-become.json" --slurpfile dispatcher "$name-dispatcher.json" \
            --argjson first "${spans[0]}" --argjson last "${spans[1]}" \
            '{become: $become[0], dispatcher: $dispatcher[0], ordinary_stack_spans: [$first, $last]}' \
            >"tail-$name.json" || exit
    done
    jq -n --rawfile incompatible_signature tail-rejected --slurpfile debug tail-debug.json \
        --slurpfile release tail-release.json \
        '{ $incompatible_signature, debug: $debug[0], release: $release[0] }' >tail.json || exit
}

package() {
    local name=$1
    mkdir -p "$name/src" || exit
    printf '[package]\nname = "%s"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n%s' \
        "$name" "$profile" >"$name/Cargo.toml" || exit
    printf 'version = 4\n\n[[package]]\nname = "%s"\nversion = "0.0.0"\n' "$name" >"$name/Cargo.lock" || exit
}

observe_build() {
    local directory=$1 rust_flags
    printf -v rust_flags '%s\x1f' "${link_flags[@]}"
    (
        cd "$directory" || exit
        test_env+=("CARGO_ENCODED_RUSTFLAGS=${rust_flags}--remap-path-prefix=$PWD=/exnative")
        run 0 cargo build --frozen --release --target "$target" --message-format=json
        sed "s|$work|/probe|g" "$stdout" >cargo-build.jsonl || exit
        run 0 cargo metadata --frozen --format-version=1 --filter-platform "$target"
        sed "s|$work|/probe|g" "$stdout" >cargo-metadata.json || exit
        jq -n --slurpfile metadata cargo-metadata.json --slurpfile events cargo-build.jsonl '
            $metadata[0] as $graph |
            ($graph.packages | map({key: .id, value: .name}) | from_entries) as $names |
            {
                active_features: ($graph.resolve.nodes | map({key: $names[.id], value: .features}) | from_entries),
                compiled_packages: ([$events[] | select(.reason == "compiler-artifact" and (.fresh | not)) |
                    $names[.package_id]] | unique)
            }' >"$work/$directory-graph.json" || exit
    ) || exit
}

inspect_binary() {
    local binary=$1 name=$2 size
    run 0 readelf -hlWd "$binary"
    grep -Fq 'Advanced Micro Devices X86-64' "$stdout" || die "unexpected architecture in $name"
    if grep -Eq '\b(INTERP|NEEDED|RPATH|RUNPATH)\b' "$stdout"; then die "dynamic dependency in $name"; fi
    if grep -aFq /nix/store/ "$binary"; then die "embedded Nix path in $name"; fi
    run 0 readelf -SW "$binary"
    awk '
        /^ *\[ *[0-9]+\]/ {
            sub(/^ *\[ *[0-9]+\] +/, "")
            if ($1 ~ /^\.(text|rodata|data|bss)$/)
                print $1, strtonum("0x" $5)
        }
    ' "$stdout" >sections || exit
    size=$(stat -c %s "$binary") || exit
    jq -nR --argjson file_bytes "$size" '
        { $file_bytes, section_bytes: ([inputs | split(" ") | {key: .[0], value: (.[1] | tonumber)}] | from_entries) }
        | if .section_bytes | has(".text") then . else error("missing text section") end
    ' <sections >"$name-size.json" || exit
}

package_probes() {
    run 0 elixir -r "$fixtures/hello.ex" -e 'Hello.main()'
    expect_bytes "$stdout" $'hello world\n'
    cp "$stdout" oracle.out || exit

    local generated=generated-hello handwritten=handwritten-hello
    package "$generated"
    cat >"$generated/src/main.rs" <<'RUST'
use std::io::{self, Write};

fn main() -> io::Result<()> {
    io::stdout().lock().write_all(&[104, 101, 108, 108, 111, 32, 119, 111, 114, 108, 100, 10])
}
RUST
    package "$handwritten"
    cp "$fixtures/handwritten-hello.rs" "$handwritten/src/main.rs" || exit

    mkdir -p dependencies/{src,.cargo} || exit
    cp "$fixtures/dependency-control/src/main.rs" dependencies/src/main.rs || exit
    cp "$fixtures/dependency-control/Cargo.lock" dependencies/Cargo.lock || exit
    cat "$fixtures/dependency-control/Cargo.toml" >dependencies/Cargo.toml || exit
    printf '%s' "$profile" >>dependencies/Cargo.toml || exit
    printf '[source.crates-io]\nreplace-with = "vendored"\n[source.vendored]\ndirectory = "%s"\n' \
        "$vendor" >dependencies/.cargo/config.toml || exit
    observe_build dependencies
    jq -e '.active_features.ibig == ["std"] and .active_features.tokio == ["rt"] and
        ((.compiled_packages | index("ibig")) != null) and ((.compiled_packages | index("tokio")) != null)' \
        dependencies-graph.json >/dev/null || die 'dependency graph control was not observed'
    run 0 env -i PATH=/nonexistent LC_ALL=C "$work/dependencies/target/$target/release/exnative-m0-dependency-control"
    expect_bytes "$stdout" $'1361129467683753853853498429727072845824\n'

    local name binary evidence
    for name in "$generated" "$handwritten"; do
        if grep -Eq '^\[(.*\.)?dependencies(\]|\.)' "$name/Cargo.toml"; then die "unexpected dependencies for $name"; fi
        observe_build "$name"
        jq -e --arg name "$name" '. == {active_features: {($name): []}, compiled_packages: [$name]}' \
            "$name-graph.json" >/dev/null || die "unexpected hello build graph for $name"
        binary=$work/$name/target/$target/release/$name
        run 0 env -i PATH=/nonexistent LC_ALL=C "$binary"
        cmp -s "$stdout" oracle.out || die "$name differs from the Elixir oracle"
        inspect_binary "$binary" "$name"
        jq -s 'add' "$name-graph.json" "$name-size.json" >"$name.json" || exit
        install -m 755 "$binary" "$out/bin/$name" || exit
        evidence=$out/share/exnative-m0/$name
        mkdir "$evidence" || exit
        cp "$name"/{Cargo.toml,Cargo.lock,cargo-metadata.json,cargo-build.jsonl} "$evidence/" || exit
        cp "$name/src/main.rs" "$evidence/main.rs" || exit
    done

    jq -n --slurpfile dependency_control dependencies-graph.json --slurpfile generated "$generated.json" \
        --slurpfile handwritten "$handwritten.json" '
        $handwritten[0].file_bytes as $baseline |
        ([32768, ($baseline / 4 | floor)] | max) as $budget |
        ($generated[0].file_bytes - $baseline) as $overhead |
        if $overhead > $budget then error("hello exceeds its size budget") else
            {dependency_control: $dependency_control[0], "generated-hello": $generated[0],
             "handwritten-hello": $handwritten[0], budget_bytes: $budget, overhead_bytes: $overhead}
        end
    ' >packages.json || exit
}

release_guard
mapfile -d '' -t rust_sources < <(find "$fixtures" -name '*.rs' -type f -print0 | sort -z)
(( ${#rust_sources[@]} > 0 )) || die 'missing Rust fixtures'
run 0 rustfmt --check --edition 2024 "${rust_sources[@]}"
run 0 rustc -vV
rustc_version=$(<"$stdout")
[[ $rustc_version == *5f4effd579500175af844241eb179e756190f1e7* ]] || die 'unexpected Rust pin'
run 0 cargo -V
cargo_version=$(<"$stdout")
run 0 elixir --version
elixir_version=$(<"$stdout")
[[ $elixir_version == *'Elixir 1.20.5'* ]] || die 'unexpected Elixir pin'
run 0 elixir -e '
    IO.puts(String.trim(File.read!(Path.join([to_string(:code.root_dir()), "releases", "28", "OTP_VERSION"]))))
    IO.puts(:re.version())
    IO.puts(Enum.join(Tuple.to_list(String.Unicode.version()), "."))
    unless Regex.named_captures(~r/(?<=#)(?<id>\d+)/, "#42") == %{"id" => "42"}, do: exit(:regex_probe_failed)
'
expect_bytes "$stdout" $'28.5.0.8\n10.47 2025-10-21\n17.0.0\n'
mapfile -t versions <"$stdout"
run 0 elixir "$root/examples/root-lifecycle.exs"
expect_bytes "$stdout" $'supervised worker ready\nroot supervisor stopped\n'
jq -Rs 'split("\n")[:-1]' "$stdout" >lifecycle.json || exit

run 0 elixir -r "$root/frontend/capture.exs" "$fixtures/frontend-test.exs"
frontend=$(sed -n 's/^Result: \([0-9][0-9]*\) passed$/\1/p' "$stdout")
if [[ ! $frontend =~ ^[0-9]+$ ]] || ((frontend < 2)); then die 'frontend tests did not pass'; fi
# Capturing BEAM metadata cannot replace an executable startup check.
cat >capture-loader.ex <<'EX'
defmodule CaptureLoader do
  @on_load :init
  def init, do: :ok
  def main, do: :ok
end
EX
run 0 elixir -r "$root/frontend/bindings.exs" -r "$root/frontend/capture.exs" \
  -r "$root/frontend/closures.exs" -r "$root/frontend/enumerable_delegates.exs" \
  -r "$root/frontend/exchange.exs" "$root/frontend/main.exs" capture-loader.ex capture-loader.frame
grep -aFq '"status":"source_error"' capture-loader.frame || die 'capture dropped a module load callback'
grep -aFq '@on_load in CaptureLoader requires the independent frontend' capture-loader.frame || die 'missing callback diagnostic'
tail_probes
package_probes

encoded_flags=$(printf '%s\n' "${link_flags[@]}" | jq -Rsc 'split("\n")[:-1]') || exit
jq -n --arg target "$target" --argjson link_flags "$encoded_flags" \
    --arg rustc "$rustc_version" --arg cargo "$cargo_version" --arg elixir "$elixir_version" \
    --arg otp_version "${versions[0]}" --arg oracle_regex_version "${versions[1]}" \
    --arg oracle_unicode_version "${versions[2]}" --slurpfile lifecycle lifecycle.json \
    --argjson passed "$frontend" --slurpfile tail tail.json --slurpfile packages packages.json '
    {platform: "linux-amd64", $target, $link_flags, versions: {$rustc, $cargo, $elixir},
     $otp_version, $oracle_regex_version, $oracle_unicode_version, oracle_root_lifecycle: $lifecycle[0],
     frontend: {$passed}, tail: $tail[0], packages: $packages[0]}
' >"$out/share/exnative-m0/report.json" || exit

printf 'ExNative M0 probes passed\n'
