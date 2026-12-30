defmodule BareTree do
  use Supervisor
  def init(flags), do: {:ok, {flags, []}}
end

defmodule ReturningChild do
  use GenServer

  def start_link(owner), do: GenServer.start_link(__MODULE__, owner)

  @impl true
  def init(owner) do
    send(owner, {:ready, self()})
    {:ok, nil}
  end
end

defmodule PartialTree do
  def init({owner, first, second, timeout}) do
    flags = :maps.remove(:intensity, %{strategy: :one_for_one, intensity: 0, period: 5})
    spec = %{id: :child, start: {ReturningChild, :start_link, [owner]},
             type: :supervisor, restart: :temporary, shutdown: timeout}
    child = :maps.remove(second, :maps.remove(first, spec))
    {:ok, {flags, [child]}}
  end
end

defmodule StartBare do
  def run do
    Process.flag(:trap_exit, true)
    {:ok, first} = Supervisor.start_link(BareTree, %{})
    IO.inspect(Supervisor.stop(first))
    {:ok, second} = Supervisor.start_link(BareTree, %{strategy: :rest_for_one})
    IO.inspect(Supervisor.stop(second))
    {:ok, third} = Supervisor.start_link(BareTree, %{intensity: 1180591620717411303424})
    IO.inspect(Supervisor.stop(third))
    IO.inspect(Supervisor.start_link(BareTree, %{period: -1180591620717411303424}))
    # Required keys are checked before the negative timeout.
    IO.inspect(:supervisor.start_link(PartialTree, {self(), :id, :id, -1}))
    IO.inspect(:supervisor.start_link(PartialTree, {self(), :start, :start, -1}))
    IO.inspect(:supervisor.start_link(PartialTree, {self(), :start, :id, -1}))
    restart(:type)
    restart(:shutdown)
  end

  defp restart(field) do
    {:ok, tree} = :supervisor.start_link(PartialTree, {self(), :restart, field, 2500})
    receive do
      {:ready, pid} -> GenServer.stop(pid, :normal)
    end
    # Both missing options matter. Zero intensity or a temporary
    # child would prevent the second start.
    receive do
      {:ready, pid} -> IO.inspect(Process.alive?(pid))
    end
    IO.inspect(Supervisor.stop(tree))
  end
end
