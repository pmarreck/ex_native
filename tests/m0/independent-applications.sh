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
config :routing, :routes, left: Router.Left, right: Router.Right, label: Router.Missing
config :routing, left: Router.Left, right: Router.Right
config :routing, :optional, Router.Left
config :routing, :metadata, tag: :initial, keep: :kept
config :routing, :live, Router.Left
config :routing, :paths, handler: Router.Left, label: Router.Missing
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
config :routing, :metadata, tag: :staged
config :routing,
  if((IO.puts("key"); System.get_env("EXN_ROUTE") == "right"), do: :live, else: :note),
  if(IO.puts("value") == :ok, do: right, else: left)
field = if System.get_env("EXN_ROUTE") == "right", do: :handler, else: :label
config :routing, :paths, Keyword.put([], field, right)
if System.get_env("EXN_ROUTE") == "right" do
  config :routing, :optional, right
  config :routing, :metadata, tag: :updated
else
  config :routing, :only_left, nil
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
    routes = Application.fetch_env!(:routing, :routes)
    key = if System.get_env("EXN_ROUTE") == "right", do: :right, else: :left
    IO.inspect(read(routes, :label) == Router.Missing)
    IO.puts(apply(read(routes, key), :run, []))
    IO.puts(apply(Application.fetch_env!(:routing, :optional), :run, []))
    IO.inspect(Application.get_env(:routing, :only_left, :absent))
    metadata = Application.fetch_env!(:routing, :metadata)
    IO.inspect({Keyword.get(metadata, :tag), Keyword.get(metadata, :keep)})
    IO.puts(apply(Application.fetch_env!(:routing, :live), :run, []))
    paths = Application.fetch_env!(:routing, :paths)
    IO.puts(apply(Keyword.get(paths, :handler), :run, []))
    IO.inspect(Keyword.get(paths, :label) == Router.Right)
    IO.puts(apply(Application.fetch_env!(:routing, key), :run, []))
    IO.inspect(Application.fetch_env(:routing, key))
    IO.inspect(:application.get_env(:routing, key))
    result = Application.get_env(:routing,
      if((IO.puts("read key"); key == :right), do: :right, else: :missing),
      (IO.puts("read default"); :fallback))
    IO.inspect(result)
    {:ok, receiver} = Application.fetch_env(:routing, key)
    IO.puts(apply(receiver, :run, []))
    app = if key == :right, do: :routing, else: :absent_app
    IO.inspect(Keyword.get(Application.get_all_env(app), :selected, :absent))
    IO.inspect(Keyword.get(:application.get_all_env(app), :selected, :absent))
  end

  defp read(options, key) do
    Keyword.get(options, key)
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
    {
      printf 'key\nvalue\n'
      printf ':%s\ntrue\n%s\ntrue\n%s\n%s\n' "$route" "$route" "$route" "$route"
      if [[ $route == right ]]; then
        printf ':absent\n{:updated, :kept}\n'
        printf 'right\nright\nfalse\n'
      else
        printf 'nil\n{:staged, :kept}\n'
        printf 'left\nleft\ntrue\n'
      fi
      printf '%s\n' "$route"
      printf '{:ok, Router.%s}\n' "${route^}" "${route^}"
      printf 'read key\nread default\n'
      if [[ $route == right ]]; then
        printf 'Router.Right\n'
        printf 'right\n:right\n:right\n'
      else
        printf ':fallback\n'
        printf 'left\n:absent\n:absent\n'
      fi
    } | diff -u - "$actual"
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

# Ask Mix and the independent evaluator to compute the same application
# defaults, version and local dependency in two build environments.
mkdir -p calculated/{lib,packages/helper/lib}
cat >calculated/mix.exs <<'EX'
defmodule Calculated.MixProject do
  use Mix.Project
  @version "0.1.0"
  def project, do: [app: :calculated, version: @version, deps: deps()]
  def application, do: [env: [mode: mode(Mix.env()), target: Mix.target(), version: @version]]
  defp mode(:test), do: :testing
  defp mode(_), do: :development
  defp deps, do: [{:helper, path: "packages/helper"}]
end
EX
cat >calculated/packages/helper/mix.exs <<'EX'
defmodule Helper.MixProject do
  use Mix.Project
  def project, do: [app: :helper, version: "0.1.0"]
end
EX
cat >calculated/packages/helper/lib/helper.ex <<'EX'
defmodule Helper do
  def answer, do: 42
end
EX
mkdir calculated/config
cat >calculated/config/config.exs <<'EX'
import Config
limit = if config_env() == :test, do: 5, else: 2
config :calculated, :options, [retry: [floor: limit, max: 10], location: %{"region" => :east}, note: nil]
limit = limit + 7
config :calculated, :options, retry: [max: limit]
config :calculated, :built, {config_env(), config_target()}
config :calculated, first: :main_first, second: :main_second
config :helper, first: :dep_first, second: :dep_second
EX
cat >calculated/config/runtime.exs <<'EX'
import Config
board = config_target()
config :calculated, :startup, {config_env(), board}
EX
cat >calculated/lib/main.ex <<'EX'
defmodule Calculated do
  @built Application.compile_env!(:calculated, :built)
  @minimum Application.compile_env!(:calculated, [:options, :retry, :floor])
  @maximum Application.compile_env!(:calculated, [:options, :retry, :max])
  @region Application.compile_env!(:calculated, [:options, :location, "region"])
  @note Application.compile_env(:calculated, [:options, :note], :default)
  @missing Application.compile_env(:calculated, [:options, :note, :nested], :default)
  def main do
    IO.inspect({Application.fetch_env!(:calculated, :mode),
                Application.fetch_env!(:calculated, :target),
                Application.fetch_env!(:calculated, :version), Helper.answer()})
    IO.inspect({@minimum, @maximum, @region, @note, @missing})
    IO.inspect({@built, Application.fetch_env!(:calculated, :startup)})
    app = if Application.fetch_env!(:calculated, :mode) == :testing, do: :helper, else: :calculated
    key = if Application.fetch_env!(:calculated, :target) == :host, do: :first, else: :second
    IO.inspect(Application.fetch_env!(app, key))
  end
end
EX
for profile in dev test test-board; do
  (
    export MIX_ENV=${profile%-board} MIX_TARGET=host
    if [[ $profile == test-board ]]; then export MIX_TARGET=board; fi
    if [[ $mode == oracle ]]; then (cd calculated && mix compile); fi
    for target in native actor; do
      name="calculated-$profile-$target"
      observe calculated "$target" Calculated.main "$name"
      grep -Fx "{{:$MIX_ENV, :$MIX_TARGET}, {:$MIX_ENV, :$MIX_TARGET}}" "$out/$name"
      case "$profile" in
        dev) result=:main_first ;;
        test) result=:dep_first ;;
        test-board) result=:dep_second ;;
      esac
      grep -Fx "$result" "$out/$name"
      if [[ $MIX_ENV == test ]]; then
        grep -Fx '{:testing, :'"$MIX_TARGET"', "0.1.0", 42}' "$out/$name"
        grep -Fx '{5, 12, :east, nil, :default}' "$out/$name"
      else
        grep -Fx '{:development, :host, "0.1.0", 42}' "$out/$name"
        grep -Fx '{2, 9, :east, nil, :default}' "$out/$name"
      fi
    done
  )
done
