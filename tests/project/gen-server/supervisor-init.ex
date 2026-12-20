defmodule Service do
  use GenServer

  def start_link(input), do: GenServer.start_link(__MODULE__, input)
  def start_link(_left, _right), do: raise("wrong arity")
  def init({parent, supervisor}) do
    send(parent, {:started, self(), supervisor})
    {:ok, parent}
  end
end

defmodule Tree do
  use Supervisor

  def init(parent) do
    send(parent, {:initializer, self(), Process.whereis(:tree)})
    Supervisor.init([{Service, {parent, self()}}], strategy: :one_for_one)
  end
end

defmodule StartTree do
  def run do
    IO.inspect(Tree)
    {:ok, root} = Supervisor.start_link(Tree, self(), name: :tree)
    receive do {:initializer, pid, registered} -> IO.inspect({pid == root, registered == root}) end
    child = receive do {:started, pid, supervisor} -> IO.inspect(root == supervisor); pid end
    {:error, {:already_started, same}} = Supervisor.start_link(Tree, self(), name: :tree)
    IO.inspect(same == root)
    receive do {:initializer, _, _} -> IO.puts("unexpected init") after 0 -> IO.puts("once") end
    IO.inspect(Supervisor.stop(root))
    IO.inspect({Process.alive?(child), Process.whereis(:tree)})
  end
end
