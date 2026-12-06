defmodule NativeConcurrentStartupProbe.Boot do
  def start(:normal, :probe_base), do: start_supervisor(:probe_base)

  def start(:normal, app) do
    owner = Process.whereis(:concurrent_startup_probe)
    token = make_ref()
    send(owner, {:entered, app, self(), token})

    receive do
      {^token, :start} ->
        start_supervisor(app)

      {^token, :fail} ->
        {:error, :probe_rejected}
    end
  end

  defp start_supervisor(app) do
    {:ok, supervisor} = Supervisor.start_link([], strategy: :one_for_one, name: app)
    {:ok, supervisor, app}
  end

  def stop(:probe_base), do: :ok

  def stop(app) do
    send(Process.whereis(:concurrent_startup_probe), {:stopped, app})
    :ok
  end
end

defmodule NativeConcurrentStartupProbe do

  def main do
    :ok = :logger.set_primary_config(:level, :none)
    true = Process.register(self(), :concurrent_startup_probe)
    Application.load(:probe_base)
    :ok = Application.start(:probe_base)
    IO.inspect({:initial, running()})

    worker = launch(fn -> Application.ensure_all_started(:probe_root, mode: :concurrent) end)
    leaves = enter_leaves()
    IO.inspect({:both_entered_before_release, Enum.sort(Map.keys(leaves))})
    release(leaves, :probe_left, :start)
    release(leaves, :probe_right, :start)

    receive do
      {:entered, :probe_root, pid, token} ->
        true = running() === [:probe_base, :probe_left, :probe_right]
        send(pid, {token, :start})
    end

    {:ok, apps} = result(worker)
    IO.inspect({:started, Enum.sort(apps), running()})
    IO.inspect({:already_running, :application.ensure_all_started([:probe_root, :probe_left], :temporary, :concurrent)})
    :ok = Application.stop(:probe_root)
    :ok = Application.stop(:probe_left)
    :ok = Application.stop(:probe_right)
    IO.inspect({:stopped, stopped(3)})

    worker = launch(fn -> :application.ensure_all_started([:probe_left, :probe_right], :temporary, :concurrent) end)
    leaves = enter_leaves()
    release(leaves, :probe_left, :start)
    release(leaves, :probe_right, :fail)
    IO.inspect({:failure, result(worker)})
    IO.inspect({:rollback, running(), stopped(1)})
    :ok = Application.stop(:probe_base)
    IO.puts("completed")
  end


  defp running do
    Enum.filter([:probe_base, :probe_left, :probe_right, :probe_root], fn app ->
      Process.whereis(app) !== nil
    end)
  end

  defp enter_leaves do
    first = receive do {:entered, app, pid, token} -> {app, {pid, token}} end
    second = receive do {:entered, app, pid, token} -> {app, {pid, token}} end
    leaves = Map.new([first, second])
    true = Enum.sort(Map.keys(leaves)) === [:probe_left, :probe_right]
    leaves
  end

  defp release(leaves, app, decision) do
    {pid, token} = Map.fetch!(leaves, app)
    send(pid, {token, decision})
  end

  defp launch(callback) do
    owner = self()
    token = make_ref()
    {pid, monitor} = spawn_monitor(fn -> send(owner, {token, callback.()}) end)
    {pid, monitor, token}
  end

  defp result({pid, monitor, token}) do
    receive do
      {^token, result} ->
        receive do
          {:DOWN, ^monitor, :process, ^pid, :normal} -> result
          {:DOWN, ^monitor, :process, ^pid, error} -> exit(error)
        end
      {:DOWN, ^monitor, :process, ^pid, error} -> exit(error)
    end
  end

  defp stopped(count) do
    apps = Enum.map(Range.new(1, count, 1), fn _ -> receive do {:stopped, app} -> app end end)
    Enum.sort(apps)
  end
end
