defmodule Worker do
  use GenServer

  def start_link(parent), do: GenServer.start_link(__MODULE__, {parent, :first})
  def start_link(parent, label), do: GenServer.start_link(__MODULE__, {parent, label})
  def init({parent, label}) do
    send(parent, {:started, label, self()})
    {:ok, label}
  end
end

defmodule Tree do
  use Supervisor

  def init(parent) do
    Supervisor.init([
      %{id: :left, start: {Worker, :start_link, [parent]}},
      %{id: :right, start: {Worker, :start_link, [parent, :second]}}
    ], strategy: :one_for_one)
  end
end

defmodule TwinTree do
  use Supervisor

  def init(parent) do
    Supervisor.init([
      %{id: :left, start: {Worker, :start_link, [parent, :twin]}},
      %{id: :right, start: {Worker, :start_link, [parent, :other]}}
    ], strategy: :one_for_one)
  end
end

defmodule MultipleChildren do
  def run do
    start(Tree)
    start(TwinTree)
  end

  defp start(module) do
    {:ok, root} = Supervisor.start_link(module, self(), name: :tree)
    first = receive do {:started, label, pid} -> IO.inspect(label); pid end
    second = receive do {:started, label, pid} -> IO.inspect(label); pid end
    IO.inspect({first != second, Process.alive?(first), Process.alive?(second)})
    IO.inspect(Supervisor.stop(root))
    IO.inspect({Process.alive?(first), Process.alive?(second), Process.whereis(:tree)})
  end
end
