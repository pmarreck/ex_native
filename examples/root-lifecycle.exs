defmodule ExNative.Examples.RootLifecycle do
  def main do
    root = self()
    children = [{Agent, fn -> :ready end}]
    {:ok, supervisor} = Supervisor.start_link(children, strategy: :one_for_one)
    [{Agent, worker, :worker, _modules}] = Supervisor.which_children(supervisor)
    monitor = Process.monitor(supervisor)

    requestor =
      spawn(fn ->
        send(root, {:ready, self(), Agent.get(worker, & &1)})

        receive do
          :request_shutdown -> send(root, {:stop, self()})
        end
      end)

    receive do
      {:ready, ^requestor, :ready} -> IO.puts("supervised worker ready")
    end

    send(requestor, :request_shutdown)

    receive do
      {:stop, ^requestor} -> :ok = Supervisor.stop(supervisor)
    end

    receive do
      {:DOWN, ^monitor, :process, ^supervisor, :normal} -> IO.puts("root supervisor stopped")
    end
  end
end

ExNative.Examples.RootLifecycle.main()
