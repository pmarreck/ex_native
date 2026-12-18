defmodule SupWorker do
  use GenServer
  def start_link(data), do: GenServer.start_link(__MODULE__, data, name: __MODULE__)
  @impl GenServer
  def init(data), do: {:ok, data}
  @impl GenServer
  def handle_call(:read, _from, state), do: {:reply, state, state}
end

defmodule SupIgnored do
  def child_spec(arg), do: %{id: :ignored, start: {__MODULE__, :skip, [arg]}}
  def skip(arg) do
    IO.inspect({:skip, arg})
    :ignore
  end
end

defmodule SupRoles do
  def run do
    Process.flag(:trap_exit, true)
    {:ok, root} = start(SupWorker, SupIgnored, SupWorker)
    IO.inspect(GenServer.call(SupWorker, :read))
    Process.exit(root, :shutdown)
    receive do
      {:EXIT, ^root, :shutdown} -> IO.puts("stopped")
    end
  end

  defp start(data, bare, worker), do: launch(worker, data, bare)
  defp launch(worker, data, bare) do
    Supervisor.start_link([bare, {worker, data}], strategy: :one_for_one)
  end
end
