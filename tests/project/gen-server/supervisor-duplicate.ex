defmodule Service do
  use GenServer

  def start_link(input), do: GenServer.start_link(__MODULE__, input)
  def init({parent, supervisor}) do
    send(parent, {:started, self(), supervisor})
    {:error, :refused}
  end
end

defmodule Tree do
  use Supervisor

  def init(parent) do
    send(parent, {:initializer, self(), Process.whereis(:tree)})
    Supervisor.init([{Service, {parent, self()}}, {Service, {parent, self()}}], strategy: :one_for_one)
  end
end

defmodule RejectTree do
  def run do
    Process.flag(:trap_exit, true)
    IO.inspect(Supervisor.start_link(Tree, self(), name: :tree))
    IO.inspect(Process.whereis(:tree))
  end
end
