defmodule NativeStopContract.App do
  def start(:normal, :initial) do
    owner = Application.fetch_env!(:native_stop_contract, :owner)
    spawn(fn ->
      send(owner, {:worker, self()})
      receive do :finish -> :ok end
    end)
    {:error, :refused}
  end
end

defmodule NativeStopContract do
  def main do
    observe(fn _leader -> :ok end)
  end

  def observe(retirement) do
    :ok = Application.put_env(:native_stop_contract, :owner, self())
    {:error, {:native_stop_contract, {:refused, {NativeStopContract.App, :start, [:normal, :initial]}}}} =
      Application.ensure_all_started(:native_stop_contract)
    worker = receive do {:worker, worker} when is_pid(worker) -> worker end
    {:group_leader, leader} = Process.info(worker, :group_leader)
    leader_reference = Process.monitor(leader)
    receive do {:DOWN, ^leader_reference, :process, ^leader, _reason} -> :ok end
    :ok = retirement.(leader)
    IO.inspect({:failed, Process.alive?(worker), Process.alive?(leader), :application.get_application(worker)})
    reference = Process.monitor(worker)
    send(worker, :finish)
    receive do
      {:DOWN, ^reference, :process, ^worker, reason} -> IO.inspect({:ended, reason})
    end
    IO.puts("completed")
  end
end
