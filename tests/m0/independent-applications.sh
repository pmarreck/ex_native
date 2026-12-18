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

source "$sources/m0/independent-observe.sh"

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

source "$sources/m0/independent-routing.sh"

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
mkdir -p calculated/{lib,packages/{helper,extra,testing,hardware}/lib}
cat >calculated/mix.exs <<'EX'
defmodule Calculated.MixProject do
  use Mix.Project
  @version "0.1.0"
  def project, do: [app: :calculated, version: @version, elixir: requirement(), deps: deps()]
  defp requirement, do: if(Version.match?(@version, "~> 0.1"), do: "~> 1.20", else: "~> 99.0")
  def application, do: [env: [mode: mode(Mix.env()), target: Mix.target(), version: @version]]
  defp mode(:test), do: :testing
  defp mode(_), do: :development
  defp deps do
    [
      {:helper, path: "packages/helper"},
      {:extra, path: "packages/extra", only: [:dev, :test], env: :test},
      {:testing, path: "packages/testing", only: :test, targets: :host},
      {:hardware, path: "packages/hardware", only: :test, targets: [:board, :sim]}
    ]
  end
end
EX
cat >calculated/packages/extra/mix.exs <<'EX'
defmodule Extra.MixProject do
  use Mix.Project
  def project, do: [app: :extra, version: "0.1.0"]
  def application, do: [env: [settings: {Mix.env(), Mix.target()}]]
end
EX
cat >calculated/packages/testing/mix.exs <<'EX'
defmodule Testing.MixProject do
  use Mix.Project
  def project, do: [app: :testing, version: "0.1.0"]
end
EX
cat >calculated/packages/hardware/mix.exs <<'EX'
defmodule Hardware.MixProject do
  use Mix.Project
  def project, do: [app: :hardware, version: "0.1.0"]
end
EX
cat >calculated/packages/helper/mix.exs <<'EX'
defmodule Helper.MixProject do
  use Mix.Project
  def project do
    [app: :helper, version: "0.1.0",
     deps: [{:missing, path: "../missing", only: [:test, :dev]}]]
  end
  def application, do: [env: [settings: {Mix.env(), Mix.target()}]]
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
    IO.inspect(Application.spec(:calculated, :applications))
    IO.inspect({Application.fetch_env!(:helper, :settings), Application.fetch_env!(:extra, :settings)})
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
      grep -Fx "{{:prod, :$MIX_TARGET}, {:test, :$MIX_TARGET}}" "$out/$name"
      case "$profile" in
        dev) suffix='' ;;
        test) suffix=', :testing' ;;
        test-board) suffix=', :hardware' ;;
      esac
      grep -Fx "[:kernel, :stdlib, :elixir, :helper, :extra$suffix]" "$out/$name"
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
# parser corpus: captured ansi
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
# parser corpus: captured ansi
} >>ansi.ex
if [[ $mode == rust ]]; then capture_parser_source ansi ansi.ex; fi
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
mkdir -p translator/lib translator/config
cat > translator/mix.exs <<'EX'
defmodule Reporter.MixProject do
  use Mix.Project
  def project, do: [app: :reporter, version: "0.1.0"]
  def application, do: [extra_applications: [:logger]]
end
EX
cat > translator/config/config.exs <<'EX'
import Config
config :logger, translators: [{Reporter.Handler, :translate}]
config :reporter, label: Reporter.Handler, other: Missing.Data
config :reporter, callbacks: [{Reporter.Handler, :translate}, {Reporter.Other, :check}]
EX
cat > translator/lib/reporter.ex <<'EX'
defmodule Reporter.Handler do
  def translate(:debug, :info, :report, {:logger, 42}), do: {:ok, "translated"}
end
defmodule Reporter.Other do
  def check(:debug, :info, :report, {:logger, 42}), do: {:ok, "checked"}
end
defmodule Reporter do
  def main do
    [{module, function}] = Application.fetch_env!(:logger, :translators)
    IO.inspect(apply(module, function, [:debug, :info, :report, {:logger, 42}]))
    [{first, translate}, {second, check}] = Application.fetch_env!(:reporter, :callbacks)
    IO.inspect({forward(first, translate), forward(second, check)})
    list = Application.fetch_env!(:logger, :translators)
    policy = %{translators: list, enabled: true}
    IO.inspect(dispatch(policy))
    IO.inspect(Application.fetch_env!(:reporter, :label) == Reporter.Handler)
    IO.inspect(Application.fetch_env!(:reporter, :other) == Missing.Data)
  end
  defp dispatch(policy) do
    %{translators: [{module, function}]} = policy
    apply(module, function, [:debug, :info, :report, {:logger, 42}])
  end
  defp forward(mod, fun), do: invoke(mod, fun)
  defp invoke(mod, fun), do: apply(mod, fun, [:debug, :info, :report, {:logger, 42}])
end
EX

if [[ $mode == oracle ]]; then
  (cd translator && mix compile)
fi
for target in native actor; do
  observe translator "$target" Reporter.main "translator-$target"
  test "$(grep -Fxc '{:ok, "translated"}' "$out/translator-$target")" = 2
  grep -Fx '{{:ok, "translated"}, {:ok, "checked"}}' "$out/translator-$target"
  test "$(grep -cx true "$out/translator-$target")" = 2
done
if [[ $mode == rust ]]; then
  exn explain-reachability translator --native >translator.json
  jq -e '
    ([.source_aliases[] | select(.config_receiver) | [.atom, .config_path]]
    | sort) == [["Elixir.Reporter.Handler", ["logger", "translators"]], ["Elixir.Reporter.Handler", ["reporter", "callbacks"]], ["Elixir.Reporter.Other", ["reporter", "callbacks"]]]
    and ([.source_aliases[] | select(.config_path == ["reporter", "label"] and .atom == "Elixir.Reporter.Handler" and .config_receiver == false)] | length == 1)
  ' translator.json

  # Keep only the map-based call. Swap the selected key without changing
  # either atom, and require the source report to follow the selected field.
  cp -r translator mapped
  # parser corpus: captured mapped
  echo 'config :reporter, labels: [{Reporter.Handler, :translate}]' >>mapped/config/config.exs
  capture_parser_source mapped mapped/config/config.exs
  sed -i '/IO.inspect(apply/d; s/enabled: true/labels: Application.fetch_env!(:reporter, :labels)/' mapped/lib/reporter.ex
  for key in translators labels; do
    sed -i "s/%{translators: \\[{module, function}\\]} = policy/%{$key: [{module, function}]} = policy/" mapped/lib/reporter.ex
    exn explain-reachability mapped --native >mapped.json
    jq -e --arg key "$key" '
      [.source_aliases[] | select(.config_receiver) | .config_path[1] |
       select(. == "translators" or . == "labels")] == [$key]
    ' mapped.json
  done
  # A second, equal alias and an unused pair must stay data. The receiver
  # can also be selected from a later row.
  cp -r translator repeated
  sed -i '/IO.inspect(dispatch(policy))/d' repeated/lib/reporter.ex
  sed -i 's/\[{Reporter.Handler, :translate}\]/[{Reporter.Handler, :unused}, {Reporter.Handler, :translate}]/' repeated/config/config.exs
  sed -i 's/\[{module, function}\]/[_, {module, function}]/' repeated/lib/reporter.ex
  exn explain-reachability repeated --native >repeated.json
  jq -e '[.source_aliases[] | select(.config_path == ["logger", "translators"])]
         | sort_by(.column) | map(.config_receiver) == [false, true]' repeated.json
  sed -i '/IO.inspect(apply/d' repeated/lib/reporter.ex
  exn explain-reachability repeated --native >unused.json
  jq -e 'all(.source_aliases[] | select(.config_path == ["logger", "translators"]); .config_receiver == false)' unused.json

  # A write of the same layout invalidates a static dispatch proof.
  cp -r translator changed
  sed -i '/def main do/a\    Application.put_env(:logger, :translators, [{Reporter.Handler, :other}])' changed/lib/reporter.ex
  if exn check changed --native >stdout 2>stderr; then
    echo 'specialized a replaced configuration value' >&2
    exit 1
  fi
  grep -F 'error[EXN-TYPE-UNRESOLVED]' stderr

  # An inner list's first element cannot select the outer list's first
  # callback. Reject the unresolved name instead of calling Handler.
  cp -r translator nested
  sed -i 's/\[{Reporter.Handler, :translate}\]/[{Reporter.Handler, :translate}, [{Reporter.Other, :check}]]/' nested/config/config.exs
  sed -i 's/\[{module, function}\]/[_, [{module, function}]]/' nested/lib/reporter.ex
  if exn check nested --native >stdout 2>stderr; then
    echo 'specialized a nested callback from an unrelated outer pair' >&2
    exit 1
  fi
  grep -F 'error[EXN-TYPE-UNRESOLVED]' stderr
  sed -i 's/^defmodule Reporter.Handler do/defmodule Reporter.Renamed do/' translator/lib/reporter.ex
  if exn check translator --native >stdout 2>stderr; then
    echo 'missing translator module accepted' >&2
    exit 1
  fi
  grep -F 'error[EXN-CONFIG-MODULE]' stderr
fi
