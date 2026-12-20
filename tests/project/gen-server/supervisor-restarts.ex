defmodule Worker do
  use GenServer

  def first(parent), do: GenServer.start_link(__MODULE__, {parent, :first})
  def first(parent, parent), do: GenServer.start_link(__MODULE__, {parent, :third})
  def second(_), do: raise("impossible Worker.second")
  def init({parent, label}) do
    send(parent, {:started, label, self()})
    {:ok, label}
  end
end

defmodule Other do
  def first(_), do: raise("impossible Other.first")
  def second(parent), do: GenServer.start_link(Worker, {parent, :second})
end

defmodule Tree do
  use Supervisor

  def init(parent) do
    IO.inspect({Worker, :first, [:data]})
    Supervisor.init([
      %{id: :left, start: {Worker, :first, [parent]}},
      %{id: :right, start: {Other, :second, [parent]}},
      %{id: :third, start: {Worker, :first, [parent, parent]}}
    ], strategy: :one_for_all)
  end
end

defmodule MultipleChildren do
  def run do
    {:ok, root} = Supervisor.start_link(Tree, self(), name: :tree)
    first = receive do {:started, label, pid} -> IO.inspect(label); pid end
    second = receive do {:started, label, pid} -> IO.inspect(label); pid end
    third = receive do {:started, label, pid} -> IO.inspect(label); pid end
    IO.inspect({first != second, Process.alive?(first), Process.alive?(second), Process.alive?(third)})
    :ok = GenServer.stop(first)
    again = receive do {:started, label, pid} -> IO.inspect(label); pid end
    last = receive do {:started, label, pid} -> IO.inspect(label); pid end
    next = receive do {:started, label, pid} -> IO.inspect(label); pid end
    IO.inspect({again != first, last != second, next != third})
    IO.inspect({Process.alive?(first), Process.alive?(second), Process.alive?(third)})
    IO.inspect(Supervisor.stop(root))
    IO.inspect({Process.alive?(again), Process.alive?(last), Process.alive?(next), Process.whereis(:tree)})
  end
end
