defmodule NativeLoggerBoot do
  def main do
    :ok = :logger.set_primary_config(%{level: :notice, metadata: %{before: 17}})
    :ok = :logger.add_handler(:contract, NativeLoggerBootRecorder, %{config: self()})
    view(:before)
    first = cycle()
    second = cycle()
    IO.inspect({:fresh_supervisor, first !== second})
    :ok = :logger.remove_handler(:contract)
    IO.puts("completed")
  end

  defp cycle do
    IO.inspect({:start, Application.ensure_all_started(:logger)})
    IO.inspect({:repeat, Application.ensure_all_started(:logger)})
    view(:started)
    root = case Process.whereis(Logger.Supervisor) do
      pid when is_pid(pid) -> pid
      nil -> :erlang.error(:missing_logger_supervisor)
    end
    {:group_leader, _} = Process.info(root, :group_leader)
    IO.inspect({:root_application, :application.get_application(root)})
    reference = Process.monitor(root)
    dispatch(:otp, [:otp])
    dispatch(:sasl, [:otp, :sasl])
    dispatch(:elixir, [:elixir])
    IO.inspect({:stop, Logger.App.stop()})
    receive do {:DOWN, ^reference, :process, ^root, reason} -> IO.inspect(atom_value(reason)) end
    view(:stopped)
    IO.inspect({:stop_again, Logger.App.stop()})
    root
  end

  defp view(stage) when is_atom(stage) do
    %{level: level, metadata: metadata, filters: filters} = :logger.get_primary_config()

    IO.inspect({
      stage,
      atom_value(level),
      number_or_nil(Map.get(metadata, :before)),
      atom_value(Map.get(metadata, :boot)),
      filter_ids(filters),
      is_pid(Process.whereis(Logger.Supervisor))
    })
  end

  defp atom_value(level) when is_atom(level), do: level

  defp number_or_nil(nil), do: nil
  defp number_or_nil(value) when is_integer(value), do: value

  defp filter_ids([]), do: []
  defp filter_ids([{id, _callback} | tail]) when is_atom(id), do: [id | filter_ids(tail)]

  defp dispatch(label, domain) do
    :ok = :logger.log(:info, %{contract: label}, %{domain: domain})
    receive do
      {:logged, ^label} -> IO.inspect({label, true})
    after
      0 -> IO.inspect({label, false})
    end
  end
end

defmodule NativeLoggerBootRecorder do
  def log(%{msg: {:report, %{contract: label}}}, %{config: owner}) when is_pid(owner) do
    send(owner, {:logged, label})
    :ok
  end

  def log(_, _), do: :ok
end
