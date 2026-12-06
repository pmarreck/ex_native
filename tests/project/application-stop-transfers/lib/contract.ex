defmodule NativeStopContract.App do
  def start(:normal, :initial) do
    owner = Application.fetch_env!(:native_stop_contract, :owner)
    mode = Application.fetch_env!(:native_stop_contract, :mode)
    {:ok, root} = Supervisor.start_link([], strategy: :one_for_one)
    send(owner, {:started, self(), root})

    case mode do
      :default -> {:ok, root}
      _ -> {:ok, root, {owner, root, mode}}
    end
  end

  def prep_stop([]) do
    owner = Application.fetch_env!(:native_stop_contract, :owner)
    send(owner, {:prepared, self(), :empty})
    {owner, :default}
  end

  def prep_stop({owner, root, mode}) do
    send(owner, {:prepared, self(), Process.alive?(root)})
    case mode do
      :throw -> throw({owner, :thrown})
      :exit -> exit(:refused)
      :explicit ->
        receive do :release -> {owner, :updated} end
      :root_exit -> {owner, :root_exit}
    end
  end

  def stop({owner, state}) do
    send(owner, {:stopped, self(), state})
    :ok
  end

  def stop({owner, _root, mode}) do
    send(owner, {:stopped, self(), {:original, mode}})
    :ok
  end
end

defmodule NativeStopContract do
  def main do
    :ok = Application.put_env(:native_stop_contract, :owner, self())
    cycle(:default)
    cycle(:throw)
    cycle(:exit)
    cycle(:explicit)
    cycle(:root_exit)
    IO.puts("completed")
  end

  defp cycle(mode) do
    :ok = Application.put_env(:native_stop_contract, :mode, mode)
    {:ok, [:native_stop_contract]} = Application.ensure_all_started(:native_stop_contract)
    {starter, root} =
      receive do
        {:started, starter, root} when is_pid(root) -> {starter, root}
      end
    monitor = Process.monitor(root)
    owner = self()

    case mode do
      :root_exit -> Process.exit(root, :kill)
      _ -> spawn(fn -> send(owner, {:result, :first, Application.stop(:native_stop_contract)}) end)
    end

    prepared = receive do {:prepared, ^starter, prepared} -> prepared end

    case mode do
      :explicit ->
        spawn(fn ->
          send(owner, :second_ready)
          send(owner, {:result, :second, :application.stop(:native_stop_contract)})
        end)
        receive do
          :second_ready when is_pid(starter) -> send(starter, :release)
        end
      _ -> :ok
    end

    state = receive do {:stopped, ^starter, state} -> state end
    down = receive do {:DOWN, ^monitor, :process, ^root, reason} -> reason end

    case mode do
      :root_exit -> :ok
      _ -> receive do {:result, :first, :ok} -> :ok end
    end

    case mode do
      :explicit -> receive do {:result, :second, {:error, {:not_started, :native_stop_contract}}} -> :ok end
      _ -> :ok
    end

    IO.inspect({mode, prepared, state, down, Process.alive?(root)})
  end
end
