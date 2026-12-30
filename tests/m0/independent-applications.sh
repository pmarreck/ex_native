#!/usr/bin/env bash
# Run in two separate derivations. Only the comparison sees both outputs.
set -euo pipefail
sources=$1
mode=$2
logger_script=$3
float_lib=${4-}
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

compare_program() {
  local fixture=$1 entry=$2 name=$3 target=${4-native}
  if [[ $mode == oracle ]]; then
    elixir -r "$fixture" -e "$entry()" >"$out/$name"
  else
    exn emit-rust "$fixture" "--$target" --entry "$entry/0" --out-dir "$name"
    jq -e '.original == {} and .original_macro_expansions == {} and
           .unmeasured_macro_functions == []' "$name/reachability.json" >/dev/null
    RUSTFLAGS="-L native=$float_lib" build_independent_program "$name"
    env -i PATH=/unavailable "$name/target/debug/exnative-application" >"$out/$name"
  fi
  grep -Fx completed "$out/$name"
}

# The macro emits two modules at a single use site. Compare their
# execution here and their entire expanded payloads in expanderComparison.
for target in native actor; do
  compare_program "$sources/expander/cases/generated-module.ex" GeneratedClient.run "generated-module-$target" "$target"
done

if [[ $mode == rust ]]; then
  cat >contract-passthrough.ex <<'EX'
defmodule ContractPass do
  defp result(0), do: {:ok, :input}
  defp result(1), do: {:error, :missing}
  defp result(_), do: {:error, :invalid}
  @spec convert(integer()) :: {:ok, :output} | {:error, :missing | :invalid}
  def convert(n) do
    with {:ok, _} <- result(n), do: {:ok, :output}
  end
  @spec narrow(integer()) :: {:ok, :output} | {:error, :missing}
  def narrow(n) do
    with {:ok, _} <- result(n), do: {:ok, :output}
  end
  @spec guarded(integer()) :: {:ok, :output} | {:error, :missing | :invalid}
  def guarded(n) do
    with {:ok, x} when x == :other <- result(n), do: {:ok, :output}
  end
  def valid, do: convert(1)
  def wrong, do: narrow(2)
  def skipped, do: guarded(0)
end
EX
  cat >contract-aliases.ex <<'EX'
defmodule ContractAliases do
  @typep token :: integer()
  @type id :: token()
  @type result :: :ok
  @type tree :: :leaf | {tree(), tree()}
  @type state :: :ready | :busy
  @type tagged :: {:ready, integer()} | {:busy, integer()}
  @spec same(:ready) :: :ready
  def same(x), do: x
  @spec choose(integer()) :: state()
  def choose(0), do: :ready
  def choose(_), do: :busy
  @spec pair(integer()) :: tagged()
  def pair(n), do: {choose(n), n}
  @spec states(integer()) :: [state()]
  def states(n), do: [choose(n), same(:ready)]
  @spec flags(integer()) :: true | false
  def flags(n), do: n == 0
  @spec report(integer()) :: {:ok, :created} | {:error, :invalid}
  def report(0), do: {:ok, :created}
  def report(_), do: {:error, :invalid}
  @spec forward(integer()) :: {:ok, :created} | {:error, :invalid}
  def forward(n), do: report(n)
  @spec reports() :: [{:ok, :created} | {:error, :invalid}]
  def reports, do: [report(0), report(1)]
  @spec sizes(integer()) :: {:ready, non_neg_integer()} | {:busy, non_neg_integer()}
  def sizes(n), do: {choose(n), abs(n)}
  @spec nested(integer()) :: {:ok, {:a, integer()}} | {:ok, {:b, integer()}}
  def nested(0), do: {:ok, {:a, 1}}
  def nested(n), do: {:ok, {:b, n}}
  @spec choices(integer()) :: [:a] | [:b]
  def choices(0), do: [:a]
  def choices(_), do: [:b]
  @spec boolean_flag(integer()) :: boolean()
  def boolean_flag(n), do: n == 0
  @spec accepts(id()) :: result()
  def accepts(_), do: :ok
  def valid, do: {pair(0), states(1), flags(1), accepts(42), report(1),
                  sizes(-1), nested(0), choices(2), boolean_flag(1), forward(2), reports()}
  def wrong_input, do: accepts(:other)
  def wrong_literal, do: same(:busy)
  @spec wrong_set(integer()) :: state()
  def wrong_set(0), do: :ready
  def wrong_set(_), do: :unexpected
  def wrong_union, do: wrong_set(1)
  @spec wrong_tag() :: {:ready, integer()} | {:busy, binary()}
  def wrong_tag, do: {:busy, 12}
  @spec mismatch(integer()) :: {:ok, :created} | {:error, :invalid}
  def mismatch(0), do: {:ok, :created}
  def mismatch(_), do: {:error, :created}
  def wrong_pair, do: mismatch(1)
  defp bad_result(0), do: {:ok, :created}
  defp bad_result(_), do: {:error, :unexpected}
  @spec wrong_payload() :: {:ok, :created} | {:error, :invalid}
  def wrong_payload, do: bad_result(1)
  defp one_name(0), do: {:ok, :invalid}
  defp one_name(_), do: {:error, :invalid}
  @spec wrong_partner() :: {:ok, :created} | {:error, :invalid}
  def wrong_partner, do: one_name(1)
  @spec wrong_sign() :: {:ready, pos_integer()} | {:busy, non_neg_integer()}
  def wrong_sign, do: {:busy, -2}
  @spec wrong_output() :: result()
  def wrong_output, do: :other
  @spec recursive() :: tree()
  def recursive, do: :leaf
end
EX
  for target in native actor; do
    # Dependencies and the Phoenix probe allow generators without else.
    EXN_ALLOW_MISSING_ELSE=1 exn check contract-passthrough.ex "--$target" --entry ContractPass.valid/0
    for entry in wrong skipped; do
      rc=0
      EXN_ALLOW_MISSING_ELSE=1 exn check contract-passthrough.ex "--$target" --entry "ContractPass.$entry/0" --diagnostics json >stdout 2>stderr || rc=$?
      test "$rc" = 1
      jq -se 'map(select(.severity=="error") | .code) == ["EXN-TYPE-CONTRACT"]' stderr
    done
    exn check contract-aliases.ex "--$target" --entry ContractAliases.valid/0
    for entry in wrong_input wrong_output wrong_literal wrong_union wrong_tag wrong_pair wrong_sign wrong_partner wrong_payload recursive; do
      code=EXN-TYPE-CONTRACT
      if [[ $entry == recursive ]]; then code=EXN-TYPESPEC; fi
      rc=0
      exn check contract-aliases.ex "--$target" --entry "ContractAliases.$entry/0" --diagnostics json >stdout 2>stderr || rc=$?
      test "$rc" = 1
      jq -se --arg code "$code" 'map(select(.severity=="error") | .code) == [$code]' stderr
    done
  done
fi

# The same lookup can produce a valid module, an absent module or
# ordinary data. Arguments run before badarg, once per attempted call.
cat >mixed-receiver.ex <<'EX'
defmodule MixedReceiver do
  def main do
    run(:call)
    run(:count)
    run(:label)
    run(:nested)
    run(:absent)
    run(:flag)
    run(:none)
    run(:map)
    run(:fun)
    zero(:call)
    zero(:count)
    zero(:map)
    zero(:fun)
    IO.puts("completed")
  end

  defp zero(key) do
    table = %{call: Receiver, count: 7, map: %{run: 1}, fun: %{run: &Receiver.run/1}}
    receiver = Map.fetch!(table, key)
    try do
      IO.inspect(apply(receiver, :run, []))
    rescue
      e in ArgumentError -> IO.puts(Exception.message(e))
    end
  end

  defp run(key) do
    table = %{call: Receiver, count: 7, label: "text", nested: {:ok, 2}, absent: Absent, flag: true, none: nil,
      map: %{run: 1}, fun: %{run: &Receiver.run/1}}
    receiver = Map.fetch!(table, key)
    try do
      IO.inspect(apply(receiver, :run, [argument(key)]))
    rescue
      e in ArgumentError -> IO.puts(Exception.message(e))
      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})
    end
    try do
      IO.inspect(apply(receiver, :run, [argument(key)]))
    catch
      :error, :badarg -> IO.puts("badarg")
      :error, :undef -> IO.puts("undef")
    end
  end

  defp argument(key) do
    IO.inspect({:argument, key})
    key
  end
end

defmodule Receiver do
  def run, do: :success
  def run(a), do: {:success, a}
end
EX
compare_program mixed-receiver.ex MixedReceiver.main mixed-native
if [[ $mode == oracle ]]; then
  cp "$out/mixed-native" "$out/mixed-actor"
else
  compare_program mixed-receiver.ex MixedReceiver.main mixed-actor actor
fi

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
    build_independent_program "$name"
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

source "$logger_script"

source "$sources/m0/independent-routing.sh"
source "$sources/m0/independent-bit-sizes.sh"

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

source "$sources/m0/independent-calculated.sh"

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
compare_program ansi.ex AnsiSequences.main sequences
test "$(grep -c '^:function_clause$' "$out/sequences")" = 6

for target in native actor; do
  query="$sources/project/module-queries.ex"
  compare_program "$query" ModuleQueries.main "queries-$target" "$target"
  if [[ $mode == rust ]]; then
    # Neither a negative test nor a different signature or branch gives
    # permission to call the callback on this receiver.
    for change in \
      's/true <- function_exported?/false <- function_exported?/' \
      's/false -> :skipped/false -> adapter.validate_dependency()/' \
      's/:validate_dependency, 0/:other, 0/' \
      's/:validate_dependency, 0/:validate_dependency, 1/'; do
      # parser corpus: captured module-queries
      sed "$change" "$query" >unchecked.ex
      capture_parser_source module-queries unchecked.ex
      rc=0
      exn check unchecked.ex "--$target" --entry ModuleQueries.main/0 >stdout 2>stderr || rc=$?
      test "$rc" = 1
      grep -F 'call to validate_dependency/0 needs a statically resolved module' stderr
    done
  fi
done

compare_program "$sources/project/logger-formatter-default-construction/fixture.ex" \
  NativeLoggerDefaultFormatter.main defaults
compare_program "$sources/project/logger-template-rendering/fixture.ex" \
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
compare_program custom.ex CustomFormatter.main custom
grep -Fx 'log notice request_id=42 hello' "$out/custom"
test "$(grep -Fxc "{8096, false}" "$out/custom")" = 2

compare_program "$sources/project/exception-format-mfa/fixture.ex" \
  NativeExceptionFormatMfa.main mfa
compare_program "$sources/project/exception-file-location/fixture.ex" \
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
    build_independent_program "$name"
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
    show([1.5])
    show([{:a}])
    show([[] | :red])
    IO.inspect(IO.ANSI.format_fragment([:red, :underline]))
    show([])
    show([:red, :bright])
    show([:green, ["ab", :blue], ?!])
    show(["a" | "b"])
    show([[], [:bad_sequence]])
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
compare_program control.ex TerminalControl.main control
test "$(grep -c '^invalid ANSI sequence specification:' "$out/control")" = 6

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
    show(%{event | meta: %{time: 1, ansi_color: [:red, [:bright, :underline]]}}, colored)
    {_, live} = Logger.Formatter.new(utc_log: true, format: "$message")
    :ok = Application.put_env(:elixir, :ansi_enabled, false)
    show(event, live)
    :ok = Application.put_env(:elixir, :ansi_enabled, true)
    show(event, live)
    format(~c"~ts", ["hello"], :infinity)
    format("~ts", ["ééé"], 3)
    format(:"~ts", [:hello], :infinity)
    format("~ts", [["hi", "世界"]], 3)
    format("~ts", [[97, "é", [?λ | "z"]]], :infinity)
    format("~ts", [[<<255>>, <<195>>, <<169>>]], :infinity)
    format("~ts", [[]], 0)
    format("ready~~!~n", [], :infinity)
    format("~ts:~ts", ["é", "foo"], 3)
    format("~ts~s", ["é", <<255>>], :infinity)
    format("~s", [[97, [98, 99], "ab"]], :infinity)
    format("~B ~b ~n ~c ~tc", [-33, 101, 955, 955], :infinity)
    format("~i/**/~ts", [:ignored, :done], :infinity)
    format("~p ~w", [:ok, {1, 2}], :infinity)
    format("~p", [%{a: :b}], :infinity)
    format("~p", ["abcdef"], 4)
    IO.puts("completed")
  end

  defp format(template, args, limit) do
    text = Logger.Formatter.format_event(%{msg: {template, args}, meta: %{}}, limit)
    IO.inspect(text, charlists: :as_lists)
  end

  defp show(event, options) do
    rendered = Logger.Formatter.format(event, options)
    IO.inspect(rendered)
    <<text::binary>> = IO.chardata_to_string(rendered)
    IO.puts(text)
  end
end
EX
compare_program event.ex EventFormatter.main event

cat >fragments.ex <<'EX'
defmodule FragmentConversions do
  def main do
    text([:green, ["a", :bright], ?!])
    text(["a", <<226>>, [<<130>>, <<172>>], :red, "Ω"])
    text([:blue, [<<195>>, <<169>>], "b"])
    text([:red, ?a, :reset, 0x1F604])
    text(["a" | "b"])
    disabled = IO.ANSI.format_fragment([:red, [[[:bright, ?a]], "b"]], false)
    IO.inspect({List.to_string(disabled), List.to_charlist(disabled)})
    show([:green, [?a, <<255>>], "b"])
    show([:red, "ok", <<226>>])
    show([?a, -1, ?z])
    show([?a, 0xD800])
    show([:bright, 0x110000, "a"])
    show(["text", {:bad}])
    show(["foo", 1.5])
    show([-1, 1.5])
    show([1.5, -1])
    show([<<255>>, {:bad}])
    show([?a, <<0xC2>>, ?a])
    show(["a", <<0xC2>>, <<0xFF>>])
    IO.puts("completed")
  end

  defp show(input) do
    value = IO.ANSI.format_fragment(input, true)
    string(value)
    chars(value)
  end
  defp string(value) do
    IO.inspect(List.to_string(value))
  rescue
    e in UnicodeConversionError -> IO.inspect({e.message, e.encoded})
    e in ArgumentError -> IO.puts(e.message)
  end
  defp chars(value) do
    IO.inspect(List.to_charlist(value))
  rescue
    e in UnicodeConversionError -> IO.inspect({e.message, e.encoded})
    e in ArgumentError -> IO.puts(e.message)
  end
  defp text(input) do
    list = IO.ANSI.format_fragment(input, true)
    IO.inspect(List.to_string(list))
    IO.inspect(List.to_charlist(list))
  end
end
EX
compare_program fragments.ex FragmentConversions.main fragments

cat >fragment_bytes.ex <<'EX'
defmodule FragmentBytes do
  def main do
    show([:red, [65, [255, <<0>>]], :reset])
    show([:blue, ?a | "b"])
    show([:green])
    show([])
    show([256])
    show([-1])
    show([:bright, {:bad}])
    IO.puts("completed")
  end

  defp show(input) do
    value = IO.ANSI.format_fragment(input, true)
    binary(value)
    length_of(value)
    list_binary(value)
  end

  defp binary(value) do
    IO.inspect(IO.iodata_to_binary(value))
  rescue
    e in ArgumentError -> IO.puts(e.message)
  end

  defp length_of(value) do
    IO.inspect(:erlang.iolist_size(value))
  rescue
    e in ArgumentError -> IO.puts(e.message)
  end

  defp list_binary(value) do
    IO.inspect(:erlang.list_to_binary(value))
  rescue
    e in ArgumentError -> IO.puts(e.message)
  end
end
EX
compare_program fragment_bytes.ex FragmentBytes.main fragment-bytes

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
  build_independent_program flush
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
