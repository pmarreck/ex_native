#!/usr/bin/env bash
# The project-loading check, part simple: a Mix project with path
# dependencies, its invalidation, source paths, entries and diagnostics, and
# the frontend's reachability walk.
# Usage: simple.sh HELPERS FIXTURES OUT VENDOR FRONTEND ACTOR_VENDOR
source "$2/common.sh" "$@" || exit
project=$work/project
cp -r --no-preserve=mode,ownership "$fixtures/simple" "$project" || exit

compile_and_compare() {
    local name=$1 oracle_env=$2 expected_value=$3
    run 0 exnative emit-rust "$project" --native --diagnostics json --out-dir "$work/$name"
    check_json 'all(.[]; .severity != "error")'
    build_generated "$name"
    run 0 env -i PATH=/unavailable "$work/$name/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stdout" "$expected_value"
    cp "$stdout" "$work/$name.native.out" || exit
    pushd "$project" >/dev/null || exit
    run 0 env "MIX_ENV=$oracle_env" mix run --no-start --no-compile -e 'ProjectEntrypoint.main()'
    cmp -s "$stdout" "$work/$name.native.out" || die 'native project output differs from BEAM'
    popd >/dev/null || exit
}

compile_and_compare dev dev $'41\n'
run 0 bash "$fixtures/diagnostics/mix-lock-report.sh"
grep -Eq '^Mix lock mix_lock_user[0-9]*/[A-Za-z0-9_-]+/lock_0 port=0 recorded_pid=none$' "$stdout" ||
    { cat "$stdout" >&2; die 'Mix lock report did not identify the released project lock'; }
mkdir "$work/lock-listeners" || exit
run 0 env TMPDIR="$work/lock-listeners" elixir "$fixtures/diagnostics/mix-lock-report-check.exs" \
    "$fixtures/diagnostics/mix-lock-report.sh"
expect_bytes "$stdout" $'Mix lock listener ownership and ambiguous records passed\n'
expect_bytes "$stderr" ''
test_env+=(MIX_ENV=test)
compile_and_compare test test $'49\n'
test_env+=(MIX_ENV=dev)

# A cached project must invalidate changed path-dependency bytecode.
cat > "$project/packages/util/lib/util.ex" <<'ELIXIR' || exit
defmodule ProjectUtility do
  def twice(value), do: value * 3
end
ELIXIR
compile_and_compare updated dev $'61\n'

# Honor Mix source-path configuration rather than assuming lib/.
mv "$project/lib" "$project/source" || exit
# parser corpus: not compared, as only Elixir reads it: Mix loads mix.exs.
sed 's/app: :native_project,/app: :native_project, elixirc_paths: ["source"],/' \
    "$project/mix.exs" > "$work/configured-project.exs" || exit
cp "$work/configured-project.exs" "$project/mix.exs" || exit
compile_and_compare configured dev $'61\n'

# A dependency's main/0 must not become the application entry.
cat > "$project/source/a_entry.ex" <<'ELIXIR' || exit
defmodule ProjectEntrypoint do
  require ProjectDependency
  @seed Application.compile_env(:native_project, :seed)
  def start do
    value = ProjectDependency.twice(ProjectDependency.offset(@seed))
    IO.puts(:project_atom_helper.adjust(ProjectModel.new(value).value))
  end
end
ELIXIR
run 1 exnative check "$project" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-ENTRY" and (.message | contains("no public main/0")))'
run 0 exnative check "$project" --native --entry ProjectEntrypoint.start/0 --diagnostics json
check_json 'all(.[]; .severity != "error")'
# Project loading keeps only reachable dependency code, so an explicit entry
# in a dependency must reach the frontend.
run 0 exnative check "$project" --native --entry ProjectDependency.main/0 --diagnostics json
check_json 'all(.[]; .severity != "error")'

cp -r --no-preserve=mode,ownership "$fixtures/simple" "$work/broken" || exit
cat > "$work/broken/lib/a_entry.ex" <<'ELIXIR' || exit
defmodule BrokenProject do
  def main(
ELIXIR
# One scheduler, so that Mix compiles one file at a time and a_entry.ex,
# the first, stops the compilation before another file starts. With two,
# the work done before the error depends on how far the other file got:
# the frontend's reductions varied by 17% between runs, and by 0.03% with
# one (docs/plan_context/work-budgets.md).
run 1 env 'ERL_FLAGS=+S 1:1' exnative check "$work/broken" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-SOURCE" and .severity == "error" and (.span.file | endswith("/broken/lib/a_entry.ex")) and .span.line >= 1 and (.message | contains("terminator")))'

cp -r --no-preserve=mode,ownership "$fixtures/simple" "$work/missing" || exit
# parser corpus: not compared, as only Elixir reads it: Mix loads mix.exs.
sed 's@packages/helper@missing-helper@' "$fixtures/simple/mix.exs" > "$work/missing/mix.exs" || exit
run 1 exnative check "$work/missing" --native --diagnostics json
check_json 'any(.[]; .code == "EXN-SOURCE" and (.message | contains("dependencies")))'

cp -r --no-preserve=mode,ownership "$fixtures/simple" "$work/unsupported" || exit
cat > "$work/unsupported/lib/a_entry.ex" <<'ELIXIR'
defmodule ProjectEntrypoint do
  def main, do: ProjectDependency.unsupported()
end
ELIXIR
run 1 exnative check "$work/unsupported" --native
grep -Eq '^[[:space:]]*[0-9]+ \|.*System.cmd' "$stderr" ||
    { cat "$stderr" >&2; die 'dependency error lost its source excerpt'; }
grep -Fq '/packages/helper/lib/helper.ex:' "$stderr" || die 'dependency error lost its source file'

# The frontend's dependency reachability walk.
run 0 elixir -r "$frontend/reach.exs" "$fixtures/reach-test.exs"
grep -Fqx 'Result: 6 passed' "$stdout" || { cat "$stdout" "$stderr" >&2; die 'reachability tests failed'; }

overlay=$work/file-helper-overlay
cp -r --no-preserve=mode,ownership "$fixtures/file-helper-overlay" "$overlay" || exit
run 0 exnative emit-rust "$overlay" --native --diagnostics json --out-dir "$work/file-helper-emission"
check_json 'all(.[]; .severity != "error")'
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
    "$work/file-helper-emission/reachability.json" >/dev/null || die 'file helper used original library code'
build_generated file-helper-emission
run 0 env -i PATH=/unavailable "$work/file-helper-emission/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" $'could not copy from "from" to "to": no such file or directory\n'
cp "$stdout" "$work/file-helper-emission.native.out" || exit
pushd "$overlay" >/dev/null || exit
run 0 mix run --no-start --no-compile -e 'FileHelperOverlay.main()'
cmp -s "$stdout" "$work/file-helper-emission.native.out" || die 'native file helper output differs from BEAM'
popd >/dev/null || exit

finish_part 'Mix project modules, transitive dependencies, invalidation, entries and diagnostics passed'
