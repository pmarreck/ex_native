#!/usr/bin/env bash
# Run in two separate derivations. Only the comparison sees both outputs.
set -euo pipefail
sources=$1
mode=$2
float_lib=${3-}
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
    report(app, key)
  end

  defp report(app, key) do
    IO.inspect(Keyword.get(Application.get_all_env(app), :selected, :absent))
    IO.inspect(Keyword.get(:application.get_all_env(app), :selected, :absent))
    pair(key, :routing)
  end

  defp pair(key, app) do
    IO.inspect(Application.fetch_env(app, key))
    IO.inspect(:application.get_env(app, key))
    IO.inspect(Application.get_env(app, key))
    IO.inspect(:application.get_env(app, key, (IO.puts("eager"); :unused)))
    IO.puts(apply(Application.fetch_env!(app, key), :run, []))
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
      if [[ $route == right ]]; then
        printf ':right\n:right\n'
      else
        printf ':absent\n:absent\n'
      fi
      printf '{:ok, Router.%s}\n' "${route^}" "${route^}"
      printf 'Router.%s\neager\nRouter.%s\n%s\n' "${route^}" "${route^}" "$route"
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
    IO.inspect({:returned, Application.fetch_env!(select_app(), select_key())})
  end
  defp select_app do
    IO.puts("select app")
    case Application.fetch_env!(:calculated, :mode) do
      :testing -> :helper
      _ -> :calculated
    end
  end
  defp select_key do
    IO.puts("select key")
    key(Application.fetch_env!(:calculated, :target))
  end
  defp key(:host), do: :first
  defp key(_), do: :second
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
      printf "select app\nselect key\n{:returned, %s}\n" "$result" | diff -u - <(tail -n3 "$out/$name")
      test "$(grep -c "^select " "$out/$name")" = 2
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

compare_native() {
  local fixture=$1 entry=$2 name=$3
  if [[ $mode == oracle ]]; then
    elixir -r "$fixture" -e "$entry()" >"$out/$name"
  else
    exn emit-rust "$fixture" --native --entry "$entry/0" --out-dir "$name"
    jq -e '.original == {} and .original_macro_expansions == {} and
           .unmeasured_macro_functions == []' "$name/reachability.json" >/dev/null
    RUSTFLAGS="-L native=$float_lib" cargo build --manifest-path "$name/Cargo.toml" --offline --frozen
    env -i PATH=/unavailable "$name/target/debug/exnative-application" >"$out/$name"
  fi
  grep -Fx completed "$out/$name"
}

# Exercise both families of names generated by interpolation. Each
# derivation builds this input independently, without reading VM exports.
cat "$sources/project/io-ansi-sequences/fixture.ex" >ansi.ex
{
  echo 'defmodule AnsiSequences do'
  echo '  def main do'
  for name in font_{1..9} {,light_}{black,red,green,yellow,blue,magenta,cyan,white}{,_background}; do
    echo "    IO.inspect({:$name, IO.ANSI.$name()})"
  done
  echo '    NativeAnsiSequences.configured()'
  echo '    NativeAnsiSequences.parameterized()'
  echo '    IO.puts("completed")'
  echo '  end'
  echo 'end'
} >>ansi.ex
compare_native ansi.ex AnsiSequences.main sequences
test "$(grep -c '^:function_clause$' "$out/sequences")" = 6

compare_native "$sources/project/logger-formatter-default-construction/fixture.ex" \
  NativeLoggerDefaultFormatter.main defaults
compare_native "$sources/project/logger-template-rendering/fixture.ex" \
  NativeLoggerTemplateRendering.main rendering
cat >custom.ex <<'EX'
defmodule CustomFormatter do
  def main do
    IO.inspect({Application.fetch_env!(:logger, :truncate), Application.fetch_env!(:logger, :utc_log)})
    {Logger.Formatter, defaults} = Logger.Formatter.new()
    IO.inspect({defaults.truncate, defaults.utc_log?})
    {Logger.Formatter, %Logger.Formatter{} = options} =
      Logger.Formatter.new(format: "log $level $metadata$message",
        metadata: [:request_id], utc_log: true, colors: [enabled: false], truncate: 45)
    IO.inspect({options.metadata, options.utc_log?, options.colors.enabled, options.truncate})
    rendered = Logger.Formatter.format(options.template, :notice, "hello",
      {{2000, 1, 1}, {0, 0, 0, 0}}, request_id: 42)
    <<bytes::binary>> = IO.chardata_to_string(rendered)
    IO.puts(bytes)
    IO.puts("completed")
  end
end
EX
compare_native custom.ex CustomFormatter.main custom
grep -Fx 'log notice request_id=42 hello' "$out/custom"
test "$(grep -Fxc "{8096, false}" "$out/custom")" = 2

compare_native "$sources/project/exception-format-mfa/fixture.ex" \
  NativeExceptionFormatMfa.main mfa
compare_native "$sources/project/exception-file-location/fixture.ex" \
  NativeExceptionLocation.main locations

# Run the reference in a fresh VM with both modules loaded. This keeps
# transient atoms created while parsing the source out of the comparison.
seeds=$sources/project/string-atom-seeds/fixture.ex
if [[ $mode == oracle ]]; then
  mkdir atoms
  elixirc -o atoms "$seeds"
  elixir -pa atoms -e \
    'Enum.each([StringAtomSeeds, StringAtomSeedsUnreferenced], &Code.ensure_loaded!/1); StringAtomSeeds.main()' >"$out/seeds-native"
  cp "$out/seeds-native" "$out/seeds-actor"
fi
for target in native actor; do
  name=seeds-$target
  if [[ $mode == rust ]]; then
    exn emit-rust "$seeds" "--$target" --entry StringAtomSeeds.main/0 --out-dir "$name"
    jq -e '.original == {} and .original_macro_expansions == {} and
      .unmeasured_macro_functions == [] and
      (.functions | keys | all(startswith("StringAtomSeedsUnreferenced.") | not))' \
      "$name/reachability.json" >/dev/null
    cargo build --manifest-path "$name/Cargo.toml" --offline --frozen
    env -i PATH=/unavailable "$name/target/debug/exnative-application" >"$out/$name"
  fi
  test "$(wc -l <"$out/$name")" = 10
  grep -Fx 'never_an_atom_anywhere_20261206 -> missing' "$out/$name"
  grep -Fx 'same atom: true' "$out/$name"
  grep -Fx completed "$out/$name"
done

cat >control.ex <<'EX'
defmodule TerminalControl do
  def main do
    show(:normal)
    show(:light_cyan_background)
    show(:font_9)
    show(:clear)
    show("already text")
    show(33)
    show(:cursor_up)
    show(:unknown)
    IO.puts("completed")
  end

  defp show(value) do
    render(value, true)
    render(value, false)
  end

  defp render(value, enabled) do
    IO.inspect(IO.ANSI.format_fragment(value, enabled))
  rescue
    error in ArgumentError -> IO.puts(error.message)
  end
end
EX
compare_native control.ex TerminalControl.main control
test "$(grep -c '^invalid ANSI sequence specification:' "$out/control")" = 4

cat >event.ex <<'EX'
defmodule EventFormatter do
  def main do
    {Logger.Formatter, options} = Logger.Formatter.new(utc_log: true, colors: [enabled: false],
      format: "$date $time $metadata[$level] $message", metadata: [:module, :function, :unknown, :n])
    event = %{level: :notice, msg: {:string, "hi"},
      meta: %{time: 1_234_567, n: 2, mfa: {EventFormatter, :main, 0}}}
    show(event, options)
    show(%{event | msg: {:string, "long text"}}, %{options | metadata: [], truncate: 4})
    show(%{event | meta: %{time: 1_000, n: 3}}, %{options | metadata: :all})
    {_, colored} = Logger.Formatter.new(utc_log: true, format: "$message", colors: [enabled: true, info: :green])
    show(event, colored)
    show(%{event | meta: %{time: 1, ansi_color: :red}}, colored)
    {_, live} = Logger.Formatter.new(utc_log: true, format: "$message")
    :ok = Application.put_env(:elixir, :ansi_enabled, false)
    show(event, live)
    :ok = Application.put_env(:elixir, :ansi_enabled, true)
    show(event, live)
    IO.puts("completed")
  end

  defp show(event, options) do
    rendered = Logger.Formatter.format(event, options)
    IO.inspect(rendered)
    <<text::binary>> = IO.chardata_to_string(rendered)
    IO.puts(text)
  end
end
EX
compare_native event.ex EventFormatter.main event

# The only reference to the standard handler is its registration. Flush
# must discover the module and wait for its device before the next write.
cat >flush.ex <<'EX'
defmodule FlushFailure do
  def log(_event, _config), do: :ok
  def filesync(id) when is_atom(id) do
    IO.inspect({:sync, id})
    throw(:not_available)
  end
end

defmodule WithoutSync do
  def log(_event, _config), do: :ok
end

defmodule NativeFlush do
  def main do
    :ok = :logger.set_primary_config(:level, :info)
    :ok = :logger.add_handler(:standard_probe, :logger_std_h, %{
      formatter: {__MODULE__, "[log] "}, config: %{type: :standard_io}
    })
    :ok = :logger.info("visible")
    :ok = Logger.flush()
    IO.puts("flushed")
    :ok = :logger.remove_handler(:standard_probe)
    :ok = :logger.add_handler(:unavailable, FlushFailure, %{})
    :ok = :logger.add_handler(:no_callback, WithoutSync, %{})
    :ok = Logger.flush()
    probe(:unavailable)
    probe(:no_callback)
    :ok = :logger.remove_handler(:no_callback)
    :ok = :logger.remove_handler(:unavailable)
    :ok = Logger.flush()
    IO.puts("completed")
  end

  defp probe(id) do
    {:ok, %{module: module}} = :logger.get_handler_config(id)
    checked(module, id)
  end

  defp checked(module, id) when is_atom(module) do
    case function_exported?(module, :filesync, 1) do
      true ->
        try do
          module.filesync(id)
        catch
          :throw, :not_available -> IO.puts("caught")
        end
      _ -> IO.puts("absent")
    end
  end

  def format(%{msg: {:string, text}}, prefix), do: [prefix, text, ?\n]
end
EX
if [[ $mode == oracle ]]; then
  elixir -r flush.ex -e ':ok = :logger.remove_handler(:default); NativeFlush.main()' >"$out/flush"
else
  exn emit-rust flush.ex --actor --entry NativeFlush.main/0 --out-dir flush
  jq -e '.original == {} and .original_macro_expansions == {} and
         .unmeasured_macro_functions == [] and
         (.functions | has("logger_std_h.log/2") and has("logger_std_h.filesync/1") and
          has("Logger.flush/0") and has("NativeFlush.format/2"))' flush/reachability.json >/dev/null
  cargo build --manifest-path flush/Cargo.toml --offline --frozen
  env -i PATH=/unavailable flush/target/debug/exnative-application >"$out/flush"
fi
printf '[log] visible\nflushed\n{:sync, :unavailable}\n{:sync, :unavailable}\ncaught\nabsent\ncompleted\n' | diff -u - "$out/flush"
