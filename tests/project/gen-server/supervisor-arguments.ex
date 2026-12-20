defmodule Service do
  use GenServer

  def start_link(input), do: GenServer.start_link(__MODULE__, input)
  def start_link(parent, n), do: GenServer.start_link(__MODULE__, {parent, self(), n + 1})
  def init({parent, supervisor, n}) do
    IO.inspect(n)
    send(parent, {:started, self(), supervisor})
    {:ok, parent}
  end
end

defmodule Tree do
  use Supervisor

  def init(parent) do
    send(parent, {:initializer, self(), Process.whereis(:tree)})
    Supervisor.init([%{id: :pair, start: {Service, :start_link, [parent, 41]}}], strategy: :one_for_one)
  end
end

defmodule StartTree do
  def run do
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
