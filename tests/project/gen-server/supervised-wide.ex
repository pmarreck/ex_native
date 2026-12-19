defmodule TimeoutChild do
  use GenServer

  def child_spec({owner, mode}) do
    IO.inspect({:policy, mode})
    %{
      id: :conditional,
      restart: :transient,
      shutdown: if(mode == :wide, do: 4294967296, else: 4294967295),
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

defmodule ShutdownLimit do
  def run do
    Process.flag(:trap_exit, true)
    shutdown(:bounded)
    shutdown(:wide)
  end

  defp shutdown(mode) do
    {:ok, root} = Supervisor.start_link([{TimeoutChild, {self(), mode}}], strategy: :one_for_one)
    receive do
      {:ready, pid} when is_pid(pid) ->
        ref = Process.monitor(pid)
        Process.exit(root, :shutdown)
        receive do
          {:DOWN, ^ref, :process, ^pid, :shutdown} -> IO.puts("shutdown")
        end
    end
    receive do
      {:EXIT, ^root, {:timeout_value, [{:supervisor, :shutdown, 1, [file: ~c"supervisor.erl", line: 1568]} | _]}} -> IO.puts("wide")
      {:EXIT, ^root, :shutdown} -> IO.puts("bounded")
    end
  end
end
