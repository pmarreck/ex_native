defmodule LocalTree do
  use Supervisor
  @impl true
  def init(_label), do: Supervisor.init([], strategy: :one_for_one)
end

defmodule ForwardTree do
  defp launch(address, module, marker) do
    :supervisor.start_link(address, module, marker)
  end

  defp named(name) do
    {:ok, tree} = launch({:local, name}, LocalTree, LocalTree)
    IO.inspect({name, :erlang.whereis(name) == tree})
    {:error, {:already_started, other}} = launch({:local, name}, LocalTree, LocalTree)
    IO.inspect(other == tree)
    :ok = Supervisor.stop(tree)
    IO.inspect(:erlang.whereis(name))
  end

  def run do
    named(:worker)
    named(nil)
    {:ok, tree} = Supervisor.start_link(LocalTree, LocalTree, name: nil)
    IO.inspect(:erlang.whereis(nil))
    :ok = Supervisor.stop(tree)
  end
end
