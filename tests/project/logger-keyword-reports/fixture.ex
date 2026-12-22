defmodule NativeLoggerKeywordReports do
  def main do
    :ok = :logger.set_primary_config(%{level: :info})
    :ok = :logger.add_handler(:keyword_probe, NativeLoggerKeywordRecorder, %{config: self()})
    :ok = :logger.log(:info, [{:message, "first"}, {:status, 7}, {:message, "duplicate"}])
    :ok = :logger.log(:warning, [{:batch, 2}, {:extra, [:nested]}], %{marker: :second})
    :ok = :logger.log(:debug, [{:message, "filtered"}], %{marker: :hidden})
    :ok = :logger.macro_log(%{marker: :macro}, :debug, [label: :list])
    observe()
    observe()
    observe()
    :ok = :logger.remove_handler(:keyword_probe)
    receive do
      {:report, _, _, _, _, _} -> IO.puts("unexpected extra report")
    after
      0 -> IO.puts("completed")
    end
  end

  defp observe do
    receive do
      {:report, level, report, marker, reporter, pid} ->
        IO.inspect({level, report, marker, self() === reporter, self() === pid}, width: 120)
    after
      0 -> :erlang.error(:missing_synchronous_logger_report)
    end
  end
end

defmodule NativeLoggerKeywordRecorder do
  def log(%{level: level, msg: {:report, report}, meta: meta}, %{config: owner})
      when is_pid(owner) do
    send(owner, {:report, level, report, Map.get(meta, :marker, :missing), self(), Map.fetch!(meta, :pid)})
    :ok
  end
end
