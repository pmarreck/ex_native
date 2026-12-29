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

defmodule ShutdownPolicy do
  def init({owner, limit}) do
    child = %{id: :returned, modules: :dynamic, shutdown: limit,
      start: {TimeoutChild, :start_link, [owner]}}
    {:ok, {%{strategy: :one_for_one}, [child]}}
  end
end

defmodule ZeroShutdown do
  def init(owner) do
    child = %{id: :zero, modules: [], shutdown: 0, start: {__MODULE__, :start_link, [owner]}}
    {:ok, {%{strategy: :one_for_one}, [child]}}
  end

  def start_link(owner) do
    pid = spawn_link(fn ->
      Process.flag(:trap_exit, true)
      send(owner, {:waiting, self()})
      receive do
        :finish -> :ok
      end
    end)
    {:ok, pid}
  end
end

defmodule ShutdownLimit do
  def run do
    Process.flag(:trap_exit, true)
    shutdown(:bounded)
    shutdown(:wide)
    {:error, {:start_spec, {:invalid_shutdown, -1}}} =
      :supervisor.start_link(ShutdownPolicy, {self(), -1})
    {:ok, root} = :supervisor.start_link(ShutdownPolicy, {self(), 4294967296})
    observe(root)
    {:ok, zero} = :supervisor.start_link(ZeroShutdown, self())
    receive do
      {:waiting, pid} when is_pid(pid) ->
        ref = Process.monitor(pid)
        :ok = Supervisor.stop(zero)
        receive do
          {:DOWN, ^ref, :process, ^pid, :killed} -> IO.puts("killed")
        end
    end
  end

  defp shutdown(mode) do
    {:ok, root} = Supervisor.start_link([{TimeoutChild, {self(), mode}}], strategy: :one_for_one)
    observe(root)
  end

  defp observe(root) do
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
