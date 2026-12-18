#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixture=$2
hello=$3
actor=$4
ffi=$5
libraries=$6
oracle=$7
setup portable-builds

for tool in nix elixir erl mix; do
    if command -v "$tool" >/dev/null; then die "$tool is available to the compiler under test"; fi
done
exn="$work/portable toolchain/bin/exn"
sdk="$work/portable toolchain/lib/exnative"
manifest="$sdk/toolchain.json"
mkdir -p -- "${exn%/*}" "$sdk" || exit
install -m 755 "$fixture/bin/exn" "$exn" || exit
install -m 644 "$fixture/lib/exnative/toolchain.json" "$manifest" || exit
jq -e '(has("frontend") or has("elixir") or has("erlang_bin")) | not' "$manifest" >/dev/null ||
    die 'VM paths in independent SDK layout'
for component in rust vendor pcre2 ryu small-sysroot fast-allocator; do
    cp -P -- "$fixture/lib/exnative/$component" "$sdk/$component" || exit
done
cp -- "$hello" hello.ex && cp -- "$actor" actor.ex && cp -- "$ffi" ffi.ex || exit

standalone() {
    local app=$1
    [[ -f $app && ! -L $app && -x $app ]] || die "expected a standalone executable at $app"
    run 0 readelf -l "$app"
    if grep -q 'INTERP' "$stdout"; then die "unexpected interpreter in $app"; fi
    run 0 readelf -d "$app"
    if grep -Eq 'NEEDED|RPATH|RUNPATH' "$stdout"; then die "unexpected dynamic dependency in $app"; fi
}

run 0 "$exn" run hello.ex --native
expect_bytes "$stdout" $'hello world\n'
for profile in release small; do
    run 0 "$exn" build hello.ex --native "--$profile" --out "hello $profile"
    expect_bytes "$stdout" ''
    standalone "hello $profile"
    run 0 "./hello $profile"
    expect_bytes "$stdout" $'hello world\n'
done
release_size=$(stat -c %s 'hello release') || exit
small_size=$(stat -c %s 'hello small') || exit
(( 2*small_size < release_size )) || die 'small output exceeded its size budget'
run 1 "$exn" build hello.ex --native --out 'hello release' --diagnostics json
last_diagnostic EXN-BUILD 'output already exists at hello release'

run 0 "$exn" build actor.ex --actor --release --workers 2 --out actor
standalone actor
run 0 ./actor
expect_bytes "$stdout" $'worker ready\nhellohello\nworker stopped\n'

cat >text.ex <<'ELIXIR'
defmodule PortableText do
  def main do
    [text] = System.argv()
    IO.puts(Regex.match?(~r/café/u, text))
    IO.puts(Float.to_string(1.25))
  end
end
ELIXIR
run 0 "$exn" run text.ex --native --fast -- café🍊
expect_bytes "$stdout" $'true\n1.25\n'

cat >float-blame.ex <<'ELIXIR'
defmodule PortableFloatBlame do
  def main do
    [left, right] = System.argv()
    left = elem(Float.parse(left), 0)
    right = elem(Float.parse(right), 0)
    IO.puts(multiply(left, right) == 0.0)
  end

  defp multiply(left, right), do: left * right
end
ELIXIR
overflow=(1000000000000000.0 1.0e305)
run 1 "$oracle" -r float-blame.ex -e 'PortableFloatBlame.main()' -- "${overflow[@]}"
expect_bytes "$stdout" ''
head -n 4 "$stderr" > float-blame.expected || exit
run 0 "$exn" build float-blame.ex --native --release --out float-blame
run 0 ./float-blame 1.5 2.0
expect_bytes "$stdout" $'false\n'
expect_bytes "$stderr" ''
run 1 ./float-blame "${overflow[@]}"
expect_bytes "$stdout" ''
diff -u float-blame.expected "$stderr" || die 'float overflow diagnostics differ from pinned Elixir'

run 0 "$exn" build float-blame.ex --native --small --out float-small
run 1 ./float-small "${overflow[@]}"
expect_bytes "$stdout" ''
expect_bytes "$stderr" $'** (ArithmeticError) bad argument in arithmetic expression\n'

run 0 "$libraries/oracle"
cp -- "$stdout" c-expected || exit
run 0 "$exn" build ffi.ex --native --release --link-static "$libraries/libexnative-fixture.a" --out ffi
standalone ffi
run 0 ./ffi
diff -u c-expected "$stdout" || die 'C ABI output differs from the C oracle'

cp -- "$manifest" known-toolchain.json || exit
jq '.native.ryu = "missing-ryu/lib"' known-toolchain.json >"$manifest" || exit
run 0 "$exn" build float-blame.ex --native --release --out float-without-ryu
run 1 ./float-without-ryu "${overflow[@]}"
expect_bytes "$stdout" ''
expect_bytes "$stderr" $'** (ArithmeticError) bad argument in arithmetic expression\n'

jq '.version = 2' known-toolchain.json >"$manifest" || exit
run 2 "$exn" check hello.ex --native --diagnostics json
jq -e '.code == "EXN-INVOCATION" and (.message | endswith("uses unsupported toolchain version 2"))' "$stderr" >/dev/null ||
    die 'unsupported toolchain version was not diagnosed'

printf 'Rust frontend and offline Cargo built standalone native and actor apps without a nix executable\n'
