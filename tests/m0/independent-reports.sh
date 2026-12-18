#!/usr/bin/env bash
# Build and run each target in isolation from its reference.
set -euo pipefail
source "$1"
mode=$2
export MIX_ENV=dev HOME=$PWD
mkdir "$out"
mkdir -p reports/lib reports/config
cat > reports/mix.exs <<'EX'
defmodule Reports.MixProject do
  use Mix.Project
  def project, do: [app: :reports, version: "0.1.0"]
  def application, do: [extra_applications: [:logger]]
end
EX
cat > reports/config/config.exs <<'EX'
import Config
config :logger, translators: [{Reports.Handler, :translate}]
EX
cat > reports/config/runtime.exs <<'EX'
import Config
config :reports, runtime_probe: System.get_env("EXN_REPORT_TEST", "boot")
EX
cat > reports/lib/reports.ex <<'EX'
defmodule Reports.Handler do
  def translate(:debug, :info, :report, {:notice, 43}), do: :unexpected
  def translate(:debug, :info, :format, {[?~, ?s], ["one"]}), do: {:ok, "line", [tag: :added]}
  def translate(:debug, :info, :report, {:logger, [entry: 7]}), do: {:ok, "list"}
  def translate(:debug, :info, :report, {:notice, 42}), do: {:ok, "matched"}
  def translate(:debug, :info, :report, {:notice, 41}), do: :skip
  def translate(:debug, :info, :report, {:notice, 40}), do: :none
end

defmodule Reports do
  def main do
    "boot" = Application.fetch_env!(:reports, :runtime_probe)
    :ok = :logger.set_primary_config(:level, :debug)
    policy = %{otp: true, sasl: false, translators: Application.fetch_env!(:logger, :translators)}
    report(40, policy)
    report(41, policy)
    report(42, policy)
    formatted(policy)
    keyword_report(policy)
    try do
      report(43, policy)
    rescue
      error in TryClauseError -> IO.inspect({error.__struct__, error.term})
    end
  end

  defp formatted(policy) do
    event = %{msg: {[?~, ?s], ["one"]}, level: :info, meta: %{line: 9}}
    %{msg: {:string, text}, meta: %{line: line, tag: tag}} = Logger.Utils.translator(event, policy)
    IO.inspect({text, line, tag})
  end

  defp keyword_report(policy) do
    event = %{msg: {:report, [entry: 7]}, level: :info, meta: %{line: 8}}
    %{msg: {:report, entries}, meta: %{report_cb: cb}} = Logger.Utils.translator(event, policy)
    {_, [text]} = cb.(entries)
    case entries do
      [{:elixir_translation, ^text}, {:entry, original}] = list when is_list(list) ->
        ^original = Keyword.get(list, :entry)
        IO.inspect({text, original})
      _ -> :erlang.error(:bad_entries)
    end
  end

  defp report(value, policy) do
    event = %{msg: {:report, %{label: :notice, report: value}}, level: :info, meta: %{line: 7}}
    case Logger.Utils.translator(event, policy) do
      %{msg: {:report, report}, meta: %{line: line, report_cb: cb}} ->
        {format, [text]} = cb.(report)
        IO.inspect({report.label, report.report, line, format == [126, 116, 115], text})
      status when is_atom(status) -> IO.inspect(status)
      _ -> :erlang.error(:bad_report)
    end
  end
end
EX

if [[ $mode == oracle ]]; then
  (cd reports && mix compile)
fi
for target in native actor; do
  observe reports "$target" Reports.main "reports-$target"
  printf '%s\n' ':ignore' ':stop' '{:notice, 42, 7, true, "matched"}' '{"line", 9, :added}' '{"list", 7}' '{TryClauseError, :unexpected}' | diff -u - "$out/reports-$target"
done

if [[ $mode == rust ]]; then
  for target in native actor; do
    exn explain-reachability reports "--$target" >"$target.json"
    jq -e '
      [.source_aliases[] | select(.config_receiver) | [.atom, .config_path]] ==
      [["Elixir.Reports.Handler", ["logger", "translators"]]]
    ' "$target.json"
  done
fi

# The first callback accepts 41, the second stops 42. Only :none
# advances to another translator, even within the same module.
mkdir -p chain/{lib,config}
cp reports/mix.exs chain/mix.exs
cp reports/config/runtime.exs chain/config/runtime.exs
cp reports/lib/reports.ex chain/lib/reports.ex
cat >chain/config/config.exs <<'EX'
import Config
config :logger, translators: [
  {Reports.First, :check},
  {Reports.First, :forward},
  {Reports.Handler, :translate}
]
config :reports, label: Reports.First
EX
cat >chain/lib/first.ex <<'EX'
defmodule Reports.First do
  def installed do
    :ok = :logger.set_primary_config(:level, :debug)
    policy = %{otp: true, sasl: false, translators: Application.fetch_env!(:logger, :translators)}
    :ok = :logger.add_primary_filter(:custom, {&Logger.Utils.translator/2, policy})
    :ok = :logger.log(:info, %{label: :notice, report: 44}, %{})
    :ok = :logger.remove_primary_filter(:custom)
    IO.puts("complete")
  end

  def selected do
    case Application.fetch_env!(:logger, :translators) do
      [_, _] -> IO.inspect(:wrong_length)
      [_, {module, function}, _] ->
        IO.inspect({module, module == Reports.First, function == :forward, module == Reports.Handler, function == :missing})
        IO.inspect(apply(module, function, [:debug, :info, :report, {:notice, 42}]))
      _ -> IO.inspect(:unexpected_list)
    end
  end

  def check(:debug, :info, :report, {:notice, 41}), do: {:ok, "first"}
  def check(:debug, :info, _, _), do: :none

  def forward(:debug, :info, :report, {:notice, 42}), do: :skip
  def forward(:debug, :info, :report, {:notice, 44}) do
    IO.puts("installed")
    :skip
  end
  def forward(:debug, :info, _, _) do
    IO.puts("forward")
    :none
  end
end
EX
if [[ $mode == oracle ]]; then
  (cd chain && mix compile)
fi
for target in native actor; do
  observe chain "$target" Reports.main "chain-$target"
  observe chain "$target" Reports.First.selected "selected-$target"
  printf '{Reports.First, true, true, false, false}\n:skip\n' | diff -u - "$out/selected-$target"
  cat <<'OUT' | diff -u - "$out/chain-$target"
forward
:ignore
{:notice, 41, 7, true, "first"}
:stop
forward
{"line", 9, :added}
forward
{"list", 7}
forward
{TryClauseError, :unexpected}
OUT
  if [[ $mode == rust ]]; then
    exn explain-reachability chain "--$target" --entry Reports.First.selected/0 |
      jq -e '[.source_aliases[] | select(.config_receiver) | [.line, .atom]] == [[4, "Elixir.Reports.First"]]'
    exn explain-reachability chain "--$target" >"chain-$target.json"
    jq -e '
      [.source_aliases[] | select(.config_receiver)] |
      all(.[]; .config_path == ["logger", "translators"]) and
      (map([.line, .atom]) | sort) ==
      [[3, "Elixir.Reports.First"], [4, "Elixir.Reports.First"], [5, "Elixir.Reports.Handler"]]
    ' "chain-$target.json"
  fi
done

observe chain actor Reports.First.installed installed
printf 'installed\ncomplete\n' | diff -u - "$out/installed"

if [[ $mode == rust ]]; then
  exn explain-reachability chain --actor --entry Reports.First.installed/0 |
    jq -e '[.source_aliases[] | select(.config_receiver) | .line] | sort == [3,4,5]'

  # A replaced field has the same atom-pair layout. The old source must
  # not be used after the policy has passed through filter storage.
  reject_stale_callback() {
    if exn check "$@" >replaced.out 2>replaced.err; then
      echo "replaced filter policy reused configured callbacks in $*" >&2
      exit 1
    fi
    grep -F 'error[EXN-TYPE-UNRESOLVED]: apply/3 needs a statically resolved function' replaced.err
  }
  cp chain/lib/first.ex original
  for update in \
    'Map.put(policy, :translators, [{Reports.First, :missing}])' \
    '%{policy | translators: [{Reports.First, :missing}]}' \
    'Map.merge(policy, %{translators: [{Reports.First, :missing}]})' \
    'Map.replace(policy, :translators, [{Reports.First, :missing}])' \
    'Map.update!(policy, :translators, fn _ -> [{Reports.First, :missing}] end)' \
    'put_in(policy, [:translators], [{Reports.First, :missing}])' \
    'Map.put(policy, if(System.get_env("ALT"), do: :translators, else: :other), [{Reports.First, :missing}])'
  do
    # parser corpus: captured reports
    sed "/^    :ok = :logger.add_primary_filter/i\\    policy = $update" original >chain/lib/first.ex
    capture_parser_source reports chain/lib/first.ex
    reject_stale_callback chain --actor --entry Reports.First.installed/0
  done

  # A struct also matches %{callbacks: ...}. Inferring the plain map's
  # receiver here used to call first/0 for both runtime branches.
  mkdir -p callbacks/{lib,config}
  cp reports/mix.exs callbacks/mix.exs
cat >callbacks/lib/reports.ex <<'EX'
defmodule Reports.Policy do
  defstruct [:callbacks]
end
defmodule Reports.First do
  def first, do: "first"
  def second, do: "second"
end
defmodule Reports do
  def main do
    policy = if System.get_env("OTHER") do
      %Reports.Policy{callbacks: [{Reports.First, :second}]}
    else
      %{callbacks: Application.fetch_env!(:reports, :callbacks)}
    end
    IO.puts(call(policy))
  end
  defp call(%{callbacks: [{module, function}]}), do: apply(module, function, [])
end
EX
cat >callbacks/config/config.exs <<'EX'
import Config
config :reports, callbacks: [{Reports.First, :first}]
EX
  for target in native actor; do
    reject_stale_callback callbacks "--$target"
  done

  # The same layout does not establish the same callback. A branch that
  # can replace this setting must still invalidate static selection.
  # parser corpus: captured reports
  cat >>reports/config/runtime.exs <<'EX'
if System.get_env("EXN_REPORT_TEST") == "change" do
  config :logger, translators: [{Reports.Handler, :changed}]
else
  config :reports, runtime_probe: "boot"
end
EX
  capture_parser_source reports reports/config/runtime.exs
  if exn check reports --native >stdout 2>stderr; then
    echo 'possible startup replacement used the original callback' >&2
    exit 1
  fi
  grep -F 'error[EXN-TYPE-UNRESOLVED]' stderr
fi
