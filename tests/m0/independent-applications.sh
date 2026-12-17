#!/usr/bin/env bash
# Run in two separate derivations. Only the comparison sees both outputs.
set -euo pipefail
sources=$1
mode=$2
export MIX_ENV=dev HOME=$PWD
mkdir "$out"
cp -r --no-preserve=mode,ownership "$sources/project/application-startup" startup
cp -r --no-preserve=mode,ownership "$sources/project/appenv" lifecycle
cp "$sources/project/environment-lifecycle/env_lifecycle.ex" lifecycle/lib/
cp "$sources/project/environment-lifecycle/runtime.exs" lifecycle/config/
cp "$sources/project/environment-lifecycle/mix.exs" lifecycle/

for project in application-concurrent logger-app-disabled-default logger-application-resource erlangdep; do
  cp -r --no-preserve=mode,ownership "$sources/project/$project" "$project"
done
if [[ $mode == oracle ]]; then
  for project in startup lifecycle application-concurrent logger-app-disabled-default logger-application-resource erlangdep; do
    (cd "$project" && mix compile)
  done
fi

observe() {
  local project=$1 target=$2 entry=$3 name=$4
  case $mode in
    oracle)
      local args=(-e "Logger.configure(level: :none); $entry()")
      if [[ $project == logger-app-disabled-default ]]; then
        args=(probe.exs)
      fi
      (cd "$project" && mix run --no-start --no-compile "${args[@]}") >"$out/$name"
      ;;
    rust)
      # Upstream-style projects contain ordinary Elixir case statements.
      EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$project" "--$target" \
        --entry "$entry/0" --out-dir "$name"
      cargo build --manifest-path "$name/Cargo.toml" --offline --frozen
      env -i PATH=/unavailable "$name/target/debug/exnative-application" >"$out/$name"
      ;;
    *) exit 2 ;;
  esac
  test -s "$out/$name"
}

observe startup actor NativeAppStartup.lifecycle boot
observe startup native NativeAppStartup.metadata metadata
observe lifecycle native EnvLifecycle.main native-env
observe lifecycle actor EnvLifecycle.actor_main actor-env
grep -Fx 'lifecycle complete' "$out/boot"
grep -Fx 'actor complete' "$out/actor-env"

# All three paths through this handler must retain the failing source
# function, arity, file and line, including when the payload is a tuple.
fixture=$sources/project/actor-caught-stacktrace/fixture.ex
for target in native actor; do
  name=frames-$target
  if [[ $mode == oracle ]]; then
    elixir -r "$fixture" -e 'NativeCaughtStacktrace.main()' >"$out/$name"
  else
    exn emit-rust "$fixture" "--$target" --out-dir "$name"
    cargo build --manifest-path "$name/Cargo.toml" --offline --frozen
    env -i PATH=/unavailable "$name/target/debug/exnative-application" >"$out/$name"
  fi
  grep -Fx completed "$out/$name"
done

observe application-concurrent actor NativeConcurrentStartupProbe.main concurrent
observe logger-application-resource actor NativeLoggerResource.main resource
observe logger-app-disabled-default actor NativeLoggerBoot.main logger
grep -Fx completed "$out/concurrent"
grep -Fx completed "$out/resource"
grep -Fx completed "$out/logger"

# Resolve the same choices at boot in each VM-free executable and in
# pinned Mix. The label has the same atom identity as a possible module.
mkdir -p routing/{lib,config}
cat >routing/mix.exs <<'EX'
defmodule Router.MixProject do
  use Mix.Project
  def project, do: [app: :routing, version: "0.1.0"]
end
EX
cat >routing/config/config.exs <<'EX'
import Config
config :routing, :route, handler: Router.Left, label: Router.Left
EX
cat >routing/config/runtime.exs <<'EX'
import Config
left = Router.Left
right = Router.Right
unless System.get_env("EXN_ROUTE") == "right" do
  config :routing, :route, handler: left
  config :routing, :selected, :left
else
  config :routing, :selected, :right
  config :routing, :route, handler: right
end
EX
cat >routing/lib/router.ex <<'EX'
defmodule Router.Left do
  def run, do: "left"
end
defmodule Router.Right do
  def run, do: "right"
end
defmodule Router do
  def main do
    options = Application.fetch_env!(:routing, :route)
    IO.inspect(Application.fetch_env!(:routing, :selected))
    IO.inspect(Keyword.get(options, :label) == Router.Left)
    IO.puts(apply(Keyword.get(options, :handler), :run, []))
  end
end
EX
if [[ $mode == oracle ]]; then
  (cd routing && mix compile)
fi
for target in native actor; do
  if [[ $mode == rust ]]; then
    exn emit-rust routing "--$target" --entry Router.main/0 --out-dir "routing-$target"
    cargo build --manifest-path "routing-$target/Cargo.toml" --offline --frozen
  fi
  for route in left right; do
    actual=$out/route-$target-$route
    if [[ $mode == oracle ]]; then
      (cd routing && EXN_ROUTE=$route mix run --no-start --no-compile -e 'Router.main()') >"$actual"
    else
      env -i PATH=/unavailable EXN_ROUTE="$route" "routing-$target/target/debug/exnative-application" >"$actual"
    fi
    printf ':%s\ntrue\n%s\n' "$route" "$route" | diff -u - "$actual"
  done
done

# Mix and the Rust reader consume the same unmodified mixed-language
# sources. Exercise the Erlang module in both runtimes, including a call
# through an Elixir module parameter and process-local state.
for target in native actor; do
  observe erlangdep "$target" ErlangEntrypoint.main "erlang-$target"
  observe erlangdep "$target" Dispatch.demo "dispatch-$target"
  observe erlangdep "$target" ErlangEntrypoint.dictionary "dictionary-$target"
  observe erlangdep "$target" ErlangErrors.run "errors-$target"
  observe erlangdep "$target" UsesMacros.run "macros-$target"
  observe erlangdep "$target" ErlangEntrypoint.library "library-$target"
  grep -Fx '{"abc", "de"}' "$out/erlang-$target"
  grep -Fx '{5, 7, :undefined}' "$out/dictionary-$target"
  grep -Fx '8' "$out/dispatch-$target"
done
