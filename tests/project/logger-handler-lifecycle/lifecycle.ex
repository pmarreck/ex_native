defmodule NativeLoggerHandlerTransactions do
  def main do
    owner = self()
    spawn(fn ->
      options = %{config: %{owner: owner, caller: self()}}
      result = :logger.add_handler(:transaction_probe, NativeLoggerTransactionHandler, options)
      send(owner, {:add_return, result === :ok})
    end)

    receive do
      {:adding, worker, worker_is_separate, nested} when is_pid(worker) ->
        IO.inspect({:adding, worker_is_separate === true, nested === true})
        IO.inspect({:before_add_commit, :logger.get_handler_config(:transaction_probe) === {:error, {:not_found, :transaction_probe}}})
        IO.inspect({:remove_pending_add, :logger.remove_handler(:transaction_probe) === {:error, {:not_found, :transaction_probe}}})
        send(worker, :release)
    end

    receive do
      {:add_return, result} -> IO.inspect({:add_return, result === true})
    end

    {:ok, committed} = :logger.get_handler_config(:transaction_probe)
    IO.inspect({:committed, committed.config.visible === true})
    IO.inspect({:configuration_view, Map.has_key?(committed.config, :owner)})

    spawn(fn ->
      result = :logger.remove_handler(:transaction_probe)
      send(owner, {:remove_return, result === :ok})
    end)

    receive do
      {:removing, worker} when is_pid(worker) ->
        {:ok, still_visible} = :logger.get_handler_config(:transaction_probe)
        IO.inspect({:before_remove_commit, still_visible.config.visible === true})
        options = %{config: %{owner: owner, caller: self()}}
        result = :logger.add_handler(:transaction_probe, NativeLoggerTransactionHandler, options)
        IO.inspect({:add_pending_remove, result === {:error, {:already_exist, :transaction_probe}}})
        send(worker, :release)
    end

    receive do
      {:remove_return, result} -> IO.inspect({:remove_return, result === true})
    end

    IO.inspect({:after_remove, :logger.get_handler_config(:transaction_probe) === {:error, {:not_found, :transaction_probe}}})
    IO.inspect({:optional_callbacks, :logger.add_handler(:no_optional, NativeLoggerNoOptional, %{}) === :ok,
      :logger.remove_handler(:no_optional) === :ok})
    missing_log = {:error, {:invalid_handler, {:function_not_exported, {NativeLoggerNoLog, :log, 2}}}}
    IO.inspect({:required_callback, :logger.add_handler(:no_log, NativeLoggerNoLog, %{}) === missing_log})
    IO.inspect({:required_rollback, :logger.get_handler_config(:no_log) === {:error, {:not_found, :no_log}}})
    IO.puts("completed")
  end
end

defmodule NativeLoggerTransactionHandler do
  def adding_handler(%{config: %{owner: owner, caller: caller} = config} = handler) do
    nested = :logger.remove_handler(:transaction_probe)
    expected = {:error, {:attempting_syncronous_call_to_self, {:remove_handler, :transaction_probe}}}
    send(owner, {:adding, self(), self() != caller, nested === expected})

    receive do
      :release -> {:ok, %{handler | config: Map.put(config, :visible, true)}}
    end
  end

  def filter_config(%{config: %{owner: _owner} = config} = handler) do
    %{handler | config: Map.delete(config, :owner)}
  end

  def removing_handler(%{config: %{owner: owner}}) do
    send(owner, {:removing, self()})

    receive do
      :release -> :ok
    end
  end

  def log(_event, _config), do: :ok
end

defmodule NativeLoggerNoOptional do
  def log(_event, _config), do: :ok
end

defmodule NativeLoggerNoLog do
  def adding_handler(config), do: {:ok, config}
end
