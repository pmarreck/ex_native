defmodule NativeLoggerStructuredCrash do
  def main do
    :ok = :logger.set_primary_config(%{level: :debug})
    :ok = :logger.add_handler(:crash_recorder, NativeLoggerStructuredCrashRecorder, %{config: self()})
    observe(:error_case, :error, :error_event)
    observe(:throw_case, :throw, :throw_event)
    observe(:exit_case, :exit, :exit_event)
    :ok = :logger.remove_handler(:crash_recorder)
    IO.puts("completed")
  end

  defp observe(id, class, marker) do
    options = %{config: %{class: class, reader: self()}}
    {:error, {:handler_not_added, {:callback_crashed, {^class, {:failure, ^marker}, stack}}}} =
      :logger.add_handler(id, NativeLoggerStructuredCrashHandler, options)

    {worker, group_leader} =
      receive do
        {:callback_worker, ^class, pid, leader} -> {pid, leader}
      end

    receive do
      {:crash_report, {^class, {:failure, ^marker}, reported_stack}, reporter, reporter_leader, meta} ->
        IO.inspect({id, reported_stack === stack, reporter === worker,
          reporter === self(), Map.get(meta, :pid) === worker,
          Map.get(meta, :gl) === :erlang.group_leader(),
          Map.get(meta, :gl) === group_leader, reporter_leader === group_leader,
          is_integer(Map.get(meta, :time)), Map.get(meta, :internal_log_event)}, width: 120)
        IO.inspect({:origin, Map.get(meta, :mfa), Map.get(meta, :file), Map.get(meta, :line)})
    end

    IO.inspect({:rollback, :logger.get_handler_config(id) === {:error, {:not_found, id}}})
  end
end

defmodule NativeLoggerStructuredCrashHandler do
  def adding_handler(%{config: %{class: class, reader: reader}}) when is_pid(reader) do
    send(reader, {:callback_worker, class, self(), :erlang.group_leader()})
    fail(class)
  end

  defp fail(:error), do: :erlang.error({:failure, :error_event})
  defp fail(:throw), do: :erlang.throw({:failure, :throw_event})
  defp fail(:exit), do: :erlang.exit({:failure, :exit_event})

  def log(_event, _config), do: :ok
end

defmodule NativeLoggerStructuredCrashRecorder do
  def log(%{level: :error, msg: {:report, report}, meta: meta}, %{config: reader})
      when is_pid(reader) do
    case report do
      [{:logger, :callback_crashed}, {:process, :logger}, {:reason, payload}] ->
        send(reader, {:crash_report, payload, self(), :erlang.group_leader(), meta})
      _ -> :ok
    end
  end
end
