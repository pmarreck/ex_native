#!/usr/bin/env bash
# Classify diagnostics by Mix application, even when a single warning
# describes requests in the project and one of its dependencies.
set -euo pipefail

mkdir -p project/lib project/deps/helper/lib
cat > project/mix.exs <<'EX'
defmodule Project.MixProject do
  use Mix.Project
  def project, do: [app: :project, version: "0.1.0", deps: [{:helper, path: "deps/helper"}]]
end
EX
cat > project/deps/helper/mix.exs <<'EX'
defmodule Helper.MixProject do
  use Mix.Project
  def project, do: [app: :helper, version: "0.1.0"]
end
EX
cat > project/deps/helper/lib/helper.ex <<'EX'
defmodule Helper do
  def run, do: ExNative.Regex.match?(ExNative.Regex.jit!(~r/a/), "a")
end
EX
cat > project/lib/main.ex <<'EX'
defmodule Main do
  def main, do: Helper.run()
end
EX

check() {
    local expected=$1 status=0
    shift
    exn check project --native --entry Main.main/0 --platform wasm32-wasip1 "$@" 2> warning || status=$?
    cat warning
    test "$status" = "$expected"
    test "$(grep -cF 'warning[EXN-REGEX-JIT]' warning)" = 1
    if (( status )); then
        grep -F 'error[EXN-WARNINGS]' warning
    fi
}

check 0
check 0 --warnings-as-errors
grep -F 'helper.ex:2:' warning
check 1 --dependency-warnings-as-errors
grep -F '1 dependency warning' warning
cat > project/lib/main.ex <<'EX'
defmodule Main do
  def main, do: Helper.run() and ExNative.Regex.match?(ExNative.Regex.jit!(~r/b/), "b")
end
EX
check 1 --warnings-as-errors
grep -F 'main.ex:2:' warning
grep -F 'helper.ex:2:' warning
check 1 --dependency-warnings-as-errors
cat > project/lib/main.ex <<'EX'
defmodule Main do
  def main, do: ExNative.Regex.match?(ExNative.Regex.jit!(~r/b/), "b")
end
EX
check 0 --dependency-warnings-as-errors
check 1 --warnings-as-errors
if grep -F 'helper.ex:' warning; then exit 1; fi
