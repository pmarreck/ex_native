defmodule ShutdownChild do
  use GenServer

  def child_spec({owner, mode}) do
    IO.inspect({:policy, mode})
    %{
      id: :conditional,
      restart: if(mode == :kill, do: :temporary, else: :transient),
      shutdown: case mode do
        :kill -> :brutal_kill
        :bounded -> 5000
        _ -> :infinity
      end,
      start: {__MODULE__, :start_link, [owner]}
    }
  end

  def start_link(owner), do: GenServer.start_link(__MODULE__, owner)

  @impl GenServer
  def init(owner) do
    Process.flag(:trap_exit, true)
    send(owner, {:ready, self()})
    {:ok, :ready}
  end
end

defmodule ShutdownPolicy do
  def run do
    Process.flag(:trap_exit, true)
    shutdown(:kill)
    shutdown(:bounded)
    shutdown(:graceful)
  end

  defp shutdown(mode) do
    {:ok, root} = Supervisor.start_link([{ShutdownChild, {self(), mode}}], strategy: :one_for_one)
    receive do
      {:ready, pid} when is_pid(pid) ->
        ref = Process.monitor(pid)
        Process.exit(root, :shutdown)
        receive do
          {:DOWN, ^ref, :process, ^pid, :killed} -> IO.puts("killed")
          {:DOWN, ^ref, :process, ^pid, :shutdown} -> IO.puts("shutdown")
        end
    end
    receive do
      {:EXIT, ^root, :shutdown} -> :ok
    end
  end
end
