defmodule BlockingChild do
  use GenServer
  def start_link(parent), do: GenServer.start_link(__MODULE__, parent)
  def init(parent) do
    Process.flag(:trap_exit, true)
    send(parent, {:ready, self()})
    {:ok, parent}
  end
  def terminate(reason, parent) do
    send(parent, {:terminating, self(), reason})
    receive do :finish -> :ok end
  end
end

defmodule SystemSupervisor do
  def run do
    Process.flag(:trap_exit, true)
    {:ok, root} = Supervisor.start_link([%{id: :child, start: {BlockingChild, :start_link, [self()]}, shutdown: :infinity}], strategy: :one_for_one)
    child = receive do {:ready, pid} -> pid end
    IO.inspect(:sys.terminate(root, :normal, 30_000))
    receive do {:terminating, ^child, reason} -> IO.inspect(reason) end
    IO.inspect({Process.alive?(root), Process.alive?(child)})
    send(child, :finish)
    receive do {:EXIT, ^root, reason} -> IO.inspect(reason) end
    IO.inspect(Process.alive?(child))
  end
end
