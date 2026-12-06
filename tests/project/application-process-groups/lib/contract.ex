defmodule NativeStopContract.App do
  def start(:normal, :initial) do
    owner = Application.fetch_env!(:native_stop_contract, :owner)
    :ok = IO.write(:erlang.group_leader(), "inside application\n")
    {:ok, root} = Supervisor.start_link([], strategy: :one_for_one)
    worker = spawn(fn ->
      send(owner, {:worker, self(), :erlang.group_leader()})
      receive do :finish -> :ok end
    end)
    send(owner, {:started, self(), root, worker, :erlang.group_leader(), :application.get_application()})
    {:ok, root}
  end
end

defmodule NativeStopContract do
  def main do
    :ok = Application.put_env(:native_stop_contract, :owner, self())
    {:ok, [:native_stop_contract]} = Application.ensure_all_started(:native_stop_contract)
    {starter, root, worker, leader, app} =
      receive do
        {:started, starter, root, worker, leader, app}
        when :erlang.andalso(is_pid(starter), :erlang.andalso(is_pid(root), is_pid(worker))) ->
          {starter, root, worker, leader, app}
      end

    worker_leader = receive do {:worker, ^worker, leader} -> leader end
    {:group_leader, root_leader} = Process.info(root, :group_leader)
    root_reference = Process.monitor(root)
    worker_reference = Process.monitor(worker)
    IO.inspect({:group, leader === root_leader, leader === worker_leader,
                        leader !== :erlang.group_leader(), starter !== leader})
    IO.inspect({:callback_application, app})
    IO.inspect({:worker_application, :application.get_application(worker)})
    IO.inspect({:outside_application, :application.get_application()})
    IO.inspect({:stopped, Application.stop(:native_stop_contract)})
    root_reason = receive do {:DOWN, ^root_reference, :process, ^root, reason} -> reason end
    worker_reason = receive do {:DOWN, ^worker_reference, :process, ^worker, reason} -> reason end
    IO.inspect({:root, root_reason, Process.alive?(root)})
    IO.inspect({:worker, worker_reason, Process.alive?(worker)})
    IO.inspect({:callback_process, Process.alive?(starter)})
    IO.inspect({:released_application, :application.get_application(worker)})
    IO.puts("completed")
  end
end
