defmodule NativeLoggerKilledWorker do
  def main do
    :ok = :logger.set_primary_config(:level, :none)
    {worker, killed} = install(:kill)
    expected = {:error, {:handler_not_added, {:logger_process_exited, worker, :killed}}}
    IO.inspect({:worker_exit, killed === expected})

    absent = {:error, {:not_found, :worker_exit_fixture}}
    IO.inspect({:failed_install_removed, :logger.get_handler_config(:worker_exit_fixture) === absent})

    {_worker, released} = install(:release)
    IO.inspect({:controller_remains_available, released === :ok,
      :logger.remove_handler(:worker_exit_fixture) === :ok})
    IO.puts("completed")
  end

  defp install(disposition) do
    owner = self()
    spawn(fn ->
      result = :logger.add_handler(:worker_exit_fixture, NativeLoggerBlockingHandler, %{config: owner})
      send(owner, {:add_result, result})
    end)

    receive do
      {:handler_started, worker} when is_pid(worker) ->
        case disposition do
          :kill -> Process.exit(worker, :kill)
          :release -> send(worker, :release)
        end

        receive do
          {:add_result, result} -> {worker, result}
        end
    end
  end
end

defmodule NativeLoggerBlockingHandler do
  def adding_handler(%{config: owner} = config) when is_pid(owner) do
    send(owner, {:handler_started, self()})
    receive do
      :release -> {:ok, config}
    end
  end

  def log(_event, _config), do: :ok
end
