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
    :ok = :logger.error(%{label: {:gen_server, :terminate}, name: :cache, state: :idle,
      reason: {:timeout, [{Worker, :handle_call, 3, [file: ~c"worker.ex", line: 11]}]},
      client_info: {:caller, :dead}, last_message: {:request, message}})
    :ok = :logger.log(:error, ~c"request ~ts count=~B result=~p", [message, 7, :ok])
    :ok = :logger.error(%{label: {:gen_server, :terminate}, name: :store, state: :idle,
      reason: {:function_clause, [{Worker, :handle_call, 3, [file: ~c"worker.ex", line: 17]}]},
      client_info: :undefined, last_message: :invalid})
    :ok = :logger.error(%{label: {:supervisor, :child_terminated}, report: [
      supervisor: {:local, :root}, errorContext: :child_terminated, reason: :killed,
      offender: [pid: :undefined, id: :jobs, mfargs: {Worker, :start_link, [7]}]]})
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
    frames = [{Caller, :request, 1, [file: ~c"client.ex", line: 31, column: 2]},
      {:maps, :get, [:key, %{}], []}]
    active = %{labeled | client_info: {:client, {:queue, frames}}}
    show(:debug, active)
    show(:info, active)
    stack = [{Worker, :handle_call, 3, [file: ~c"worker.ex", line: 11]}]
    show(:debug, %{active | reason: {:timeout, stack}})
    show(:info, %{report | reason: {{:bad_return_value, 7}, stack}})
    show(:info, %{report | reason: {:badarg, stack}})
    show(:debug, %{report | reason: {:badarith, stack}})
    show(:info, %{report | reason: {:system_limit, stack}})
    args = [{Worker, :handle_call, [:request, :caller, :state], []} | frames]
    show(:info, %{report | reason: {:cond_clause, stack}})
    show(:info, %{report | reason: {:function_clause, stack}})
    show(:info, %{report | reason: {:undef, stack}})
    show(:info, %{report | reason: {:"module could not be loaded", stack}})
    show(:info, %{report | reason: {:"function not exported", stack}})
    show(:info, %{report | reason: {:cond_clause, args}})
    show(:info, %{report | reason: {:function_clause, args}})
    show(:info, %{report | reason: {:undef, args}})
    show(:info, %{report | reason: {:"module could not be loaded", args}})
    show(:info, %{report | reason: {:"function not exported", args}})
    show(:debug, %{report | reason: {RuntimeError.exception("halt"), stack}})
    show(:info, %{report | reason: {:shutdown, []}})
    legacy(:info, [:cache, :ping, :ready, :timeout])
    legacy(:info, [:cache, :ping, :ready, :timeout, :caller, :remote])
    legacy(:debug, [:cache, :ping, :ready, :timeout, :caller])
    legacy(:debug, [:cache, :ping, :ready, :timeout, :caller, []])
    legacy(:debug, [:cache, :ping, :ready, {:function_clause, stack}, :caller, frames])
    formatter_failure([])
    formatter_failure(frames)
    show(:debug, %{labeled | name: {:global, :store}, process_label: :undefined})
    :ok = Application.put_env(:logger, :translator_inspect_opts, [charlists: :as_lists])
    show(:debug, %{labeled | state: ~c"abc", process_label: ~c"client", last_message: ~c"call"})
    IO.puts("completed")
  end

  defp legacy(level, arguments) do
    {:ok, output, metadata} = Logger.Translator.translate(level, :error, :format,
      {~c"** Generic server ~p terminating", arguments})
    IO.inspect({output, metadata}, width: :infinity)
    IO.puts(IO.iodata_to_binary(output))
  end

  defp formatter_failure(trace) do
    report = [formatter_error: Formatter, caught: {:throw, {:error, "first", :bad}, trace}]
    IO.inspect(Logger.Translator.translate(:debug, :debug, :report, {:logger, report}))
  end

  defp show(level, report) do
    {:ok, output, metadata} = Logger.Translator.translate(level, :error, :report, {:logger, report})
    IO.inspect({output, metadata}, width: :infinity)
    IO.puts(IO.iodata_to_binary(output))
  end
end
EX
compare_program server_report.ex ServerReport.main server-report

cat >child_reports.ex <<'EX'
defmodule ChildReports do
  def main do
    child = [pid: :undefined, id: :cache, mfargs: {Cache, :start_link, [1, :ok]},
      restart_type: :permanent, significant: false, shutdown: 5000, child_type: :worker]
    progress = [supervisor: {:local, :root}, started: child]
    show(:debug, :info, {{:supervisor, :progress}, progress})
    show(:info, :info, {:progress, progress})
    show(:debug, :info, {:progress, [supervisor: {:global, :jobs},
      started: [pid: :undefined, mfa: {Bridge, :start, 2}, significant: true, extra: 3]]})
    show(:debug, :debug, {{:supervisor, :progress},
      [supervisor: {:via, Registry, :workers}, started: [pid: :undefined, mod: Cache]]})
    show(:info, :info, {{:supervisor, :progress}, [supervisor: :unregistered, started: []]})
    error = [supervisor: {:local, :root}, errorContext: :start_error,
      reason: {:EXIT, :timeout}, offender: child]
    show(:debug, :error, {{:supervisor, :start_error}, error})
    show(:info, :error, {:supervisor_report, error})
    show(:info, :error, {{:error_logger, :error_report}, error})
    show(:debug, :error, {{:supervisor, :child_terminated},
      [supervisor: {:worker, Example}, errorContext: :child_terminated, reason: :killed,
       offender: [pid: :undefined, id: :jobs, mfargs: {Example, :"odd name", :undefined}]]})
    show(:debug, :error, {:supervisor_report, [supervisor: :root,
      errorContext: :shutdown_error, reason: :shutdown, offender: [nb_children: 3, id: :tasks]]})
    show(:info, :error, {{:supervisor, :shutdown}, [supervisor: :root, errorContext: :shutdown,
      reason: {:bad_return_value, 17}, offender: [pid: :undefined, mod: Example]]})
    show(:info, :error, {:supervisor_report, []})
    IO.puts("completed")
  end

  defp show(level, severity, report) do
    IO.inspect(Logger.Translator.translate(level, severity, :report, report), width: :infinity)
  end
end
EX
compare_program child_reports.ex ChildReports.main child-reports

cat >child_pid.ex <<'EX'
defmodule ChildPid do
  def main do
    owner = self()
    # Exercise the remote marker with a known PID and node identity.
    server = %{name: :cache, state: :ready, reason: :timeout, last_message: :request,
      label: {:gen_server, :terminate}, client_info: {owner, :remote}}
    {:ok, text, _metadata} = Logger.Translator.translate(:debug, :error, :report, {:logger, server})
    IO.puts(String.replace(IO.iodata_to_binary(text), inspect(owner), "SELF"))
    show({{:supervisor, :progress}, [supervisor: {:local, :top},
      started: [pid: owner, id: :child, mod: Cache]]}, owner)
    show({{:supervisor, :child_terminated}, [supervisor: :top, errorContext: :child_terminated,
      reason: :normal, offender: [pid: owner, id: :child]]}, owner)
    show({:supervisor_report, [supervisor: :top, errorContext: :shutdown,
      reason: :shutdown, offender: [pid: owner, id: :child]]}, owner)
    IO.puts("completed")
  end
  defp show(report, owner) do
    {:ok, output} = Logger.Translator.translate(:debug, :error, :report, report)
    IO.puts(String.replace(IO.iodata_to_binary(output), inspect(owner), "SELF"))
  end
end
EX
compare_program child_pid.ex ChildPid.main child-pid actor

# Report a failed callback and deliver the next event using the same
# installed handler. Test the actual implementation frames separately.
cp -r --no-preserve=mode,ownership "$sources/project/logger-app-disabled-default" logger-failure
cat >logger-failure/config/config.exs <<'EX'
import Config

config :logger,
  translators: [{BrokenReporter, :translate}],
  default_formatter: [format: "log-$level $message\n", colors: [enabled: false], utc_log: true],
  level: :info
EX
cat >logger-failure/lib/boot.ex <<'EX'
defmodule BrokenReporter do
  def translate(_, _, :report, {:logger, %{kind: :broken}}), do: raise("boom")
  def translate(_, _, :report, {:logger, %{kind: :invalid}}), do: raise(ArgumentError, "invalid report")
  def translate(_, _, :report, {:logger, %{kind: :arithmetic}}), do: :erlang.error(:badarith)
  def translate(_, _, :report, {:logger, %{kind: :next}}), do: {:ok, "still here"}
  def translate(_, _, _, _), do: :none
end

defmodule NativeLoggerBoot do
  def main do
    IO.inspect(Application.ensure_all_started(:logger))
    :ok = :logger.error(%{kind: :broken})
    :ok = :logger.error(%{kind: :invalid})
    :ok = :logger.error(%{kind: :arithmetic})
    :ok = :logger.error(%{kind: :next})
    :ok = Logger.flush()
    IO.puts("completed")
  end
end
EX
check_lifecycle logger-failure failed-translator
check_translation() {
  local line message
  echo '{:ok, [:logger]}'
  while IFS='|' read -r line message; do
    echo "log-error Failure while translating Erlang's logger event"
    echo "** $message"
    echo "    (native_logger_boot 0.1.0) lib/boot.ex:$line: BrokenReporter.translate/4"
    if [[ $mode == oracle ]]; then
      cat <<TEXT
    (logger 1.20.5) lib/logger/utils.ex:79: Logger.Utils.translate/5
    (logger 1.20.5) lib/logger/utils.ex:29: Logger.Utils.translator/2
    (kernel 10.6.3.4) logger_backend.erl:104: :logger_backend.do_apply_filters/4
    (kernel 10.6.3.4) logger_backend.erl:89: :logger_backend.apply_filters/4
    (kernel 10.6.3.4) logger_backend.erl:35: :logger_backend.log_allowed/3
TEXT
    else
      cat <<'TEXT'
    (logger 1.20.5) frontend/native_helpers/logger_utils.ex:70: Logger.Utils.dispatch/5
    (logger 1.20.5) frontend/native_helpers/logger_utils.ex:41: Logger.Utils.translator/2
TEXT
    fi
    echo "    (native_logger_boot 0.1.0) lib/boot.ex:$((line + 10)): NativeLoggerBoot.main/0"
    if [[ $mode == oracle ]]; then
      echo '    probe.exs:7: (file)'
    fi
    echo
  done <<'TEXT'
2|(RuntimeError) boom
3|(ArgumentError) invalid report
4|(ArithmeticError) bad argument in arithmetic expression
TEXT
  echo 'log-error still here'
  echo completed
}
check_translation | diff -u - "$out/failed-translator"
# Compare all shared output after validating each complete trace.
sed -i -E '/^    /{ /(BrokenReporter\.translate\/4|NativeLoggerBoot\.main\/0)$/!d; }' "$out/failed-translator"
