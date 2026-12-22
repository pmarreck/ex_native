# shellcheck shell=bash
# Uses the shared application fixtures and observer from independent-applications.sh.
# Leave the translator list at its application default. Use the same
# startup probe and check the built-in callback directly on both targets.
cp -r --no-preserve=mode,ownership "$sources/project/logger-app-disabled-default" logger-builtin
grep -Fx '  translators: [],' logger-builtin/config/config.exs
# parser corpus: captured logger-default
sed -i '/^  translators: /d' logger-builtin/config/config.exs
if grep -q translators logger-builtin/config/config.exs; then
  echo 'expected the bundled translator setting' >&2
  exit 1
fi
cat >logger-builtin/lib/reports.ex <<'EX'
defmodule BuiltinReports do
  def main do
    IO.inspect(Logger.Translator.translate(:debug, :info, :report, {:logger, %{value: 7}}))
    IO.inspect(Logger.Translator.translate(:debug, :info, :report, {:logger, %{label: :custom, value: 7}}))
    IO.inspect(Logger.Translator.translate(:debug, :info, :format, {~c"~s", ["message"]}))
    IO.inspect(Logger.Translator.translate(:debug, :info, :report, {:progress, [application: :my_app, started_at: :node]}))
    IO.inspect(Logger.Translator.translate(:debug, :notice, :report, {{:application_controller, :progress}, [application: :my_app, started_at: :node]}))
    IO.inspect(Logger.Translator.translate(:debug, :error, :format, {~c"~s ~s ~s ~s", [1, 2, 3, 4]}))
    IO.inspect(Logger.Translator.translate(:debug, :info, :report, {:std_info, [application: :my_app, exited: :shutdown, type: :temporary]}))
    IO.inspect(Logger.Translator.translate(:debug, :notice, :report, {{:application_controller, :exit}, [application: :my_app, exited: :stopped, type: :temporary]}))
    IO.inspect(Logger.Translator.translate(:debug, :error, :format, {[?* | 3], [1, 2, 3, 4]}))
    IO.inspect(Logger.Translator.translate(:debug, :error, :report, {{Task.Supervisor, :terminating}, %{name: :test}}))
    IO.inspect(Logger.Translator.translate(:debug, :debug, :report, {:logger, [formatter_error: :test]}))
    IO.inspect(Logger.Translator.translate(:debug, :debug, :report, {:logger, [formatter_error: :test, caught: {:exit, :closed, []}]}))
    IO.inspect(Logger.Translator.translate(:debug, :error, :report, {{:application_controller, :exit}, [application: :my_app, exited: {:shutdown, :x}, type: :temporary]}))
    exit_report({:bad_return_value, 42})
    exit_report({:shutdown, {"m", :start, []}})
    exit_report({:bad_call, [:status]})
    exit_report({:shutdown, {:failed_to_start_child, :worker, {:already_started, :peer}}})
    exit_report({:timeout, {Example, :start, ["s", ~c"c", :"a b"]}})
    exit_report({:bad_call, :get})
    exit_report({:bad_cast, "ping"})
    exit_report({:already_started, :worker})
    exit_report({:nodedown, :peer})
    exit_report({:timeout, {Example, :start, [1, 2]}})
    exit_report({{:EXIT, :normal}, {Example, :start, []}})
    exit_report({:bad_return, {{Example, :start, []}, 17}})
    exit_report({:bad_return, {{Example, :start, []}, {:EXIT, :timeout}}})
    exit_report({:shutdown, {:failed_to_start_child, :worker, :killed}})
    exit_report({:shutdown, {:failed_to_start_child, :worker, {:EXIT, {:timeout, {:erlang, :node, []}}}}})
  end

  defp exit_report(reason) do
    IO.inspect(Logger.Translator.translate(:debug, :info, :report, {:std_info, [application: :my_app, exited: reason, type: :temporary]}), width: :infinity)
  end
end
EX
if [[ $mode == oracle ]]; then
  (cd logger-builtin && mix compile)
else
  capture_parser_source logger-default logger-builtin/config/config.exs
  EXN_ALLOW_MISSING_ELSE=1 exn explain-reachability logger-builtin --actor --entry NativeLoggerBoot.main/0 |
    jq -e '.functions | has("Logger.Translator.translate/4")'
fi
observe logger-builtin actor NativeLoggerBoot.main builtin
diff -u "$out/logger" "$out/builtin"
for target in native actor; do
  observe logger-builtin "$target" BuiltinReports.main "reports-$target"
  cat <<'OUT' | diff -u - "$out/reports-$target"
:none
:skip
:none
{:ok, ["Application ", "my_app", " started at " | ":node"]}
{:ok, ["Application ", "my_app", " started at " | ":node"]}
:none
{:ok, ["Application ", "my_app", " exited: " | "shutdown"]}
{:ok, ["Application ", "my_app", " exited: " | ":stopped"]}
:none
:none
:none
:none
{:ok, ["Application ", "my_app", " exited: " | "shutdown: :x"]}
{:ok, ["Application ", "my_app", " exited: " | "bad return value: 42"]}
{:ok, ["Application ", "my_app", " exited: " | "{:shutdown, {\"m\", :start, []}}"]}
{:ok, ["Application ", "my_app", " exited: " | "bad call: [:status]"]}
{:ok, ["Application ", "my_app", " exited: " | "shutdown: failed to start child: :worker\n    ** (EXIT) already started: :peer"]}
{:ok, ["Application ", "my_app", " exited: " | "Example.start(\"s\", ~c\"c\", :\"a b\") returned an error: time out"]}
{:ok, ["Application ", "my_app", " exited: " | "bad call: :get"]}
{:ok, ["Application ", "my_app", " exited: " | "bad cast: \"ping\""]}
{:ok, ["Application ", "my_app", " exited: " | "already started application worker"]}
{:ok, ["Application ", "my_app", " exited: " | "no connection to peer"]}
{:ok, ["Application ", "my_app", " exited: " | "Example.start(1, 2) returned an error: time out"]}
{:ok, ["Application ", "my_app", " exited: " | "exited in: Example.start()\n    ** (EXIT) normal"]}
{:ok, ["Application ", "my_app", " exited: " | "Example.start() returned a bad value: 17"]}
{:ok, ["Application ", "my_app", " exited: " | "exited in: Example.start()\n    ** (EXIT) time out"]}
{:ok, ["Application ", "my_app", " exited: " | "shutdown: failed to start child: :worker\n    ** (EXIT) killed"]}
{:ok, ["Application ", "my_app", " exited: " | "shutdown: failed to start child: :worker\n    ** (EXIT) exited in: :erlang.node()\n        ** (EXIT) time out"]}
OUT
done
# Unimplemented crash formatters must reject the report before the
# catch-all label or ordinary-message fallback can swallow it.
if [[ $mode == rust ]]; then
  cat >logger-builtin/lib/unsupported.ex <<'EX'
defmodule UnsupportedReports do
  def main do
    check({:logger, %{label: {:gen_server, :terminate}}})
    check({{:application_controller, :exit}, [application: :my_app, exited: {:start_spec, :invalid}, type: :temporary]})
    check({{:proc_lib, :crash}, []})
    check({{:application_controller, :exit}, [application: :my_app, exited: {:shutdown, [{Example, :run, 1, []}]}, type: :temporary]})
    check({{:application_controller, :exit}, [application: :my_app, exited: {:bad_call, [{Example, :run, 1, []}]}, type: :temporary]})
  end

  defp check(report) do
    try do
      IO.inspect(Logger.Translator.translate(:debug, :error, :report, report))
    catch
      :error, reason -> IO.inspect(reason)
    end
  end
end
EX
  (
    out=$PWD/diagnostics
    mkdir "$out"
    for target in native actor; do
      observe logger-builtin "$target" UnsupportedReports.main "unsupported-$target"
      printf ':unsupported_logger_translation\n%.0s' 1 2 3 4 5 | diff -u - "$out/unsupported-$target"
    done
  )
fi

# Run a second lifecycle with translation enabled. The primary policy
# contains two filters with different arguments. Only the translator
# receives the configured callback list.
cp -r --no-preserve=mode,ownership "$sources/project/logger-app-disabled-default" logger-chain
cat >logger-chain/config/config.exs <<'EX'
import Config
config :logger,
  default_handler: false,
  translators: [{BootFilter, :translate}],
  handle_otp_reports: false,
  handle_sasl_reports: false,
  metadata: [boot: :configured],
  level: :debug
EX
cat >logger-chain/lib/filter.ex <<'EX'
defmodule BootFilter do
  def translate(:debug, :info, :report, {:logger, %{contract: :elixir}}) do
    IO.puts("translated")
    :skip
  end
end
EX
if [[ $mode == oracle ]]; then
  (cd logger-chain && mix compile)
else
  EXN_ALLOW_MISSING_ELSE=1 exn explain-reachability logger-chain --actor --entry NativeLoggerBoot.main/0 |
    jq -e '[.source_aliases[] | select(.config_receiver) | [.atom, .config_path]] ==
      [["Elixir.BootFilter", ["logger", "translators"]]]'
fi
observe logger-chain actor NativeLoggerBoot.main translated
test "$(grep -Fxc translated "$out/translated")" = 2
test "$(grep -Fxc '{:elixir, false}' "$out/translated")" = 2
test "$(grep -Fxc '{:stopped, :notice, 17, nil, [], false}' "$out/translated")" = 2
grep -Fx completed "$out/translated"
if [[ $mode == rust ]]; then
  # parser corpus: captured logger-overwrite
  sed -i '/^  def main do/a\    Application.put_env(:logger, :translators, [{BootFilter, :other}])' logger-chain/lib/boot.ex
  capture_parser_source logger-overwrite logger-chain/lib/boot.ex
  if EXN_ALLOW_MISSING_ELSE=1 exn check logger-chain --actor --entry NativeLoggerBoot.main/0 >overwrite.out 2>overwrite.err; then
    echo 'Logger startup reused an overwritten translator list' >&2
    exit 1
  fi
  grep -F 'error[EXN-TYPE-UNRESOLVED]: apply/3 needs a statically resolved function' overwrite.err
fi

check_lifecycle() {
  local project=$1 name=$2 workers
  if [[ $mode == oracle ]]; then
    (cd "$project" && mix compile)
    observe "$project" actor NativeLoggerBoot.main "$name"
  else
    EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$project" --actor \
      --entry NativeLoggerBoot.main/0 --out-dir "$name"
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
      "$name/reachability.json"
    build_independent_program "$name"
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS=$workers \
        "$name/target/debug/exnative-application" >"$name-$workers"
    done
    diff -u "$name-1" "$name-2"
    diff -u "$name-1" "$name-4"
    cp "$name-1" "$out/$name"
  fi
  grep -Fx 'completed' "$out/$name"
}

# The running handler survives stop. Removing it before stop makes room
# for the previous handler, which must receive its public configuration.
cp -r --no-preserve=mode,ownership "$sources/project/logger-app-disabled-default" logger-restored
cat >logger-restored/config/config.exs <<'EX'
import Config

config :logger,
  default_formatter: [format: "log-$level $message\n", colors: [enabled: false], utc_log: true],
  level: :info
EX
cat >logger-restored/lib/boot.ex <<'EX'
defmodule NativeLoggerBoot do
  def main do
    absent()
    cycle("plain", false)
    :ok = :logger.remove_handler(:default)
    absent()
    :ok = :logger.add_handler(:default, PreviousHandler, %{level: :error, config: :previous})
    cycle("replace", false)
    {:ok, %{module: :logger_std_h}} = :logger.get_handler_config(:default)
    :ok = :logger.remove_handler(:default)
    :ok = :logger.add_handler(:default, PreviousHandler, %{level: :error, config: :previous})
    cycle("vacate", true)
    {:ok, %{module: PreviousHandler, level: :error, config: :previous}} =
      :logger.get_handler_config(:default)
    :ok = :logger.error("after")
    :ok = :logger.remove_handler(:default)
    absent()
    IO.puts("completed")
  end

  defp cycle(message, vacate) do
    IO.inspect(Application.ensure_all_started(:logger))
    {:ok, %{module: :logger_std_h, filter_default: :log, formatter: {Logger.Formatter, _},
       filters: [remote_gl: {callback, :stop}]}} = :logger.get_handler_config(:default)
    true = is_function(callback, 2)
    :ok = :logger.info(message)
    :ok = Logger.flush()
    case vacate do
      true -> :ok = :logger.remove_handler(:default)
      false -> :ok
    end
    :ok = Logger.App.stop()
  end

  defp absent do
    {:error, {:not_found, :default}} = :logger.get_handler_config(:default)
  end
end

defmodule PreviousHandler do
  def adding_handler(%{config: :previous} = conf) do
    IO.puts("accepted original")
    {:ok, Map.put(conf, :config, :initial)}
  end
  def adding_handler(%{config: :filtered} = conf) do
    IO.puts("accepted filtered")
    {:ok, Map.put(conf, :config, :restored)}
  end
  def filter_config(%{config: :initial} = conf), do: Map.put(conf, :config, :filtered)
  def filter_config(%{config: :restored} = conf), do: Map.put(conf, :config, :previous)
  def removing_handler(%{config: :initial}), do: IO.puts("removed initial")
  def removing_handler(%{config: :restored}), do: IO.puts("removed restored")
  def log(%{msg: {:string, "after"}}, %{config: :restored}), do: IO.puts("restored")
  def log(_, _), do: :ok
end
EX
check_lifecycle logger-restored restored
grep -Fx 'accepted filtered' "$out/restored"
grep -Fx 'restored' "$out/restored"

# Removing the handler inside filter_config/1 makes the subsequent removal
# fail deterministically. Startup must succeed and stop must leave it absent.
# On the next start, the same handler occupies the slot before stop. Its
# filter callback must not run while Logger tries to restore the old one.
cp -r --no-preserve=mode,ownership "$sources/project/logger-app-disabled-default" logger-removal
cat >logger-removal/config/config.exs <<'EX'
import Config
config :logger, default_handler: false, translators: []
EX
cat >logger-removal/lib/boot.ex <<'EX'
defmodule NativeLoggerBoot do
  def main do
    :ok = :logger.add_handler(:default, SelfRemoving, %{})
    {:ok, [:logger]} = Application.ensure_all_started(:logger)
    [] = :logger.get_handler_ids()
    :ok = Logger.App.stop()
    [] = :logger.get_handler_ids()
    :ok = :logger.add_handler(:default, OriginalHandler, %{})
    {:ok, [:logger]} = Application.ensure_all_started(:logger)
    [] = :logger.get_handler_ids()
    :ok = :logger.add_handler(:default, SelfRemoving, %{})
    :ok = Logger.App.stop()
    [:default] = :logger.get_handler_ids()
    :ok = :logger.remove_handler(:default)
    IO.puts("completed")
  end
end

defmodule SelfRemoving do
  def filter_config(conf) do
    :ok = :logger.remove_handler(:default)
    IO.puts("removed")
    conf
  end
  def log(_, _), do: :ok
end

defmodule OriginalHandler do
  def log(_, _), do: :ok
end
EX
check_lifecycle logger-removal removal
grep -Fx 'removed' "$out/removal"

cat >server_report.ex <<'EX'
defmodule ServerReport do
  def main do
    report = %{label: {:gen_server, :terminate}, client_info: :undefined, last_message: {:put, 7},
      name: :cache, reason: :timeout, state: [count: 3]}
    show(:debug, report)
    show(:info, report)
    show(:debug, %{report | reason: {:shutdown, :update}, client_info: {:caller, :dead}})
    show(:info, %{report | reason: {:bad_return_value, 77}, client_info: {:caller, :dead}})
    labeled = Map.put(report, :process_label, {:cache, 1})
    show(:debug, %{labeled | client_info: {:client, {:queue, []}}})
    show(:info, %{labeled | client_info: {:client, {:queue, []}}})
    show(:debug, %{labeled | name: {:global, :store}, process_label: :undefined})
    :ok = Application.put_env(:logger, :translator_inspect_opts, [charlists: :as_lists])
    show(:debug, %{labeled | state: ~c"abc", process_label: ~c"client", last_message: ~c"call"})
    IO.puts("completed")
  end

  defp show(level, report) do
    {:ok, output, metadata} = Logger.Translator.translate(level, :error, :report, {:logger, report})
    IO.inspect({output, metadata}, width: :infinity)
    IO.puts(IO.iodata_to_binary(output))
  end
end
EX
compare_native server_report.ex ServerReport.main server-report
