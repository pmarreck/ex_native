defmodule Worker do
  use GenServer

  def start_link(parent), do: GenServer.start_link(__MODULE__, {parent, :first})
  def start_link(parent, label), do: GenServer.start_link(__MODULE__, {parent, label})
  def init({parent, label}) do
    send(parent, {:started, label, self()})
    if label == :second, do: {:error, :refused}, else: {:ok, label}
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


defmodule DuplicateTree do
  use Supervisor

  def init(parent) do
    Supervisor.init([
      %{id: :same, start: {Worker, :start_link, [parent]}},
      %{id: :same, start: {Worker, :start_link, [parent, :other]}}
    ], strategy: :one_for_one)
  end
end

defmodule SameLayout do
  use Supervisor

  def init(parent) do
    Supervisor.init([
      %{id: :first, start: {Worker, :start_link, [parent, :first]}},
      %{id: :refusing, start: {Worker, :start_link, [parent, :second]}}
    ], strategy: :one_for_one)
  end
end

defmodule MultipleFailures do
  def run do
    Process.flag(:trap_exit, true)
    check(Tree)
    check(SameLayout)
  end

  defp check(module) do
    IO.inspect(Supervisor.start_link(module, self(), name: :tree))
    first = receive do {:started, label, pid} -> IO.inspect(label); pid end
    second = receive do {:started, label, pid} -> IO.inspect(label); pid end
    IO.inspect({Process.alive?(first), Process.alive?(second), Process.whereis(:tree)})
    IO.inspect(Supervisor.start_link(DuplicateTree, self(), name: :tree))
    receive do
      {:started, _, _} -> IO.puts("unexpected child")
    after
      0 -> IO.inspect(Process.whereis(:tree))
    end
  end
end
