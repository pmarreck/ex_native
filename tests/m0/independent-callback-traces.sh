#!/usr/bin/env bash
# A callback can see its own callers, never the process that installed it.
# Compare every source frame with the pinned Elixir run in applicationFixture.
set -euo pipefail
# shellcheck source=tests/m0/independent-observe.sh
source "$1"
mode=$2
export MIX_ENV=dev HOME=$PWD
mkdir "${out:?}"
mkdir -p trace/lib
cat >trace/mix.exs <<'EX'
defmodule CallbackTrace.MixProject do
  use Mix.Project
  def project, do: [app: :callback_trace, version: "0.1.0"]
  def application, do: [mod: {CallbackTrace, []}]
end
EX
cat >trace/lib/trace.ex <<'EX'
defmodule CallbackWorker do
  use GenServer
  def init(:ready), do: {:ok, :ready}
end

defmodule CallbackTrace do
  defp trace(stage) do
    raise ArgumentError, "collect"
  rescue
    ArgumentError ->
      for {__MODULE__, name, arity, info} <- __STACKTRACE__ do
        IO.inspect({stage, name, arity, info[:line]})
      end
      :ok
  end

  def start(:normal, []) do
    trace(:start)
    {:ok, root} = Supervisor.start_link(__MODULE__, :root)
    {:ok, root, :ready}
  end

  def init(:root) do
    trace(:init)
    Supervisor.init([
      %{id: :worker, start: {__MODULE__, :start_link, []}}
    ], strategy: :one_for_one)
  end

  def start_link do
    trace(:child)
    GenServer.start_link(CallbackWorker, :ready)
  end

  def prep_stop(:ready) do
    trace(:prepare)
    :prepared
  end

  def stop(:prepared) do
    trace(:stop)
    trace(:last)
  end

  defp cycle do
    trace(:caller)
    {:ok, _} = Application.ensure_all_started(:callback_trace)
    :ok = Application.stop(:callback_trace)
  end

  def main do
    :ok = cycle()
    IO.puts("completed")
  end
end
EX
if [[ $mode == oracle ]]; then
  (cd trace && mix compile)
fi
observe trace actor CallbackTrace.main callbacks
for stage in caller start init child prepare stop last; do
  grep -F "{:$stage, :trace, 1," "$out/callbacks"
done
grep -Fx completed "$out/callbacks"
