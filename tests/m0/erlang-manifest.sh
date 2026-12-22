#!/usr/bin/env bash
set -euo pipefail
export HOME=$PWD MIX_ENV=dev
mkdir -p project/src "$out"
cp -r --no-preserve=mode,ownership "$1"/{mix.exs,lib} project
cp "$2" project/src/translation_basics.erl
cp "$3" project/src/translation_effects.erl
case $5 in
  oracle)
    cp "$6" verify.exs
    (cd project && mix compile)
    (cd project && mix run --no-start --no-compile ../verify.exs "$4") >reference
    for target in native actor; do cp reference "$out/$target"; done
    ;;
  rust)
    # Keep forwarded receivers separate from other stdlib references in
    # the manifest. They must select their own providers and diagnostics.
    cat >dispatch.ex <<'EX'
defmodule Dispatch do
  def forward(m, f, args), do: apply(m, f, args)
  def reverse, do: forward(:lists, :reverse, [[1, 2]])
  def private_call, do: forward(Dispatch, :hidden, [1])
  defp hidden(x), do: x
  def unknown, do: forward(:lists, :no_such_function, [1])
  def evaluation, do: forward(Code, :eval_string, ["1"])
  def load, do: forward(:code, :load_file, [:some_module])
  def binary_exit, do: forward(:erlang, :exit, [:ignored, :shutdown])
end
EX
    exn check dispatch.ex --native --entry Dispatch.reverse/0
    for check in private_call unknown evaluation load binary_exit; do
      case $check in
        private_call|unknown) code=EXN-CALL ;;
        evaluation|load) code=EXN-RUNTIME-CODE ;;
        binary_exit) code=EXN-TARGET ;;
      esac
      if exn check dispatch.ex --native --entry "Dispatch.$check/0" >stdout 2>stderr; then
        echo "unexpected acceptance of Dispatch.$check/0" >&2
        exit 1
      fi
      grep -F "error[$code]:" stderr
    done
    for target in native actor; do
      exn emit-rust project "--$target" --entry NativeManifest.main/0 --out-dir "$target"
      jq -e '.original == {} and .original_macro_expansions == {} and
        .unmeasured_macro_functions == []' "$target/reachability.json"
      RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-L native=$6" build_independent_program "$target"
      env -i PATH=/unavailable "$target/target/debug/exnative-application" >"$out/$target"
    done
    ;;
  *) exit 2 ;;
esac
for target in native actor; do
  test "$(grep -cvE '^(#|$)' "$4")" = "$(wc -l <"$out/$target")"
done
