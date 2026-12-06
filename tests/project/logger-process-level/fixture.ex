defmodule NativeLoggerProcessLevel do
  def main do
    IO.inspect(Logger.levels())
    :ok = :logger.set_primary_config(%{level: :debug, filter_default: :log})
    :ok = :logger.add_primary_filter(:contract_process_level, {&Logger.Utils.process_level/2, []})
    owner = self()
    :ok = :logger.add_handler(:contract_process, NativeLoggerProcessRecorder, %{config: owner})

    IO.inspect({:initial, Logger.get_process_level(owner)})
    Process.put(:logger_level, :warning)
    IO.inspect({:owner, Logger.get_process_level(owner), :erlang.get(:logger_level)})
    report(:debug_parent, :debug)
    report(:error_parent, :error)

    child = spawn(fn ->
      send(owner, {:child_level, Logger.get_process_level(self())})
      :ok = :logger.log(:debug, %{id: :debug_child})
      send(owner, :child_logged)
      receive do :finish -> :ok end
    end)

    receive do
      {:child_level, level} -> IO.inspect({:child, level})
    end
    receive do
      :child_logged -> record(:debug_child)
    end

    try do
      Logger.get_process_level(child)
    rescue
      FunctionClauseError -> IO.puts("foreign process rejected")
    end
    send(child, :finish)

    :ok = Logger.delete_process_level(owner)
    IO.inspect({:deleted, Logger.get_process_level(owner), :erlang.get(:logger_level)})
    report(:debug_reenabled, :debug)

    :ok = Logger.put_module_level(NativeLoggerProcessLevel, :error)
    IO.inspect(Logger.get_module_level(NativeLoggerProcessLevel))
    :ok = Logger.delete_all_module_levels()
    IO.inspect(Logger.get_module_level(NativeLoggerProcessLevel))
    :ok = Logger.put_module_level([NativeLoggerProcessLevel], :notice)
    :ok = Logger.delete_module_level([NativeLoggerProcessLevel])
    IO.inspect(Logger.get_module_level(NativeLoggerProcessLevel))

    :ok = :logger.remove_handler(:contract_process)
    :ok = :logger.remove_primary_filter(:contract_process_level)
    IO.puts("completed")
  end

  defp report(id, level) do
    :ok = :logger.log(level, %{id: id})
    record(id)
  end

  defp record(id) do
    receive do
      {:emitted, ^id} -> IO.inspect({id, true})
    after
      0 -> IO.inspect({id, false})
    end
  end
end

defmodule NativeLoggerProcessRecorder do
  def log(%{msg: {:report, %{id: id}}}, %{config: owner}) when is_pid(owner) do
    send(owner, {:emitted, id})
    :ok
  end

  def log(_, _), do: :ok
end
