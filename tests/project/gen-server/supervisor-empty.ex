defmodule EmptyTree do
  use Supervisor
  def init(parent) do
    send(parent, {:initializer, self(), Process.whereis(:tree)})
    Supervisor.init([], strategy: :one_for_one)
  end
end

defmodule IgnoreTree do
  use Supervisor
  def init(parent) do
    send(parent, {:ignored, self()})
    :ignore
  end
end

defmodule StartEmpty do
  def run do
    {:ok, root} = Supervisor.start_link(EmptyTree, self(), name: :tree)
    receive do {:initializer, pid, registered} -> IO.inspect({pid == root, registered == root}) end
    {:error, {:already_started, same}} = Supervisor.start_link(EmptyTree, self(), name: :tree)
    IO.inspect(same == root)
    receive do {:initializer, _, _} -> IO.puts("unexpected init") after 0 -> IO.puts("once") end
    IO.inspect(Supervisor.stop(root))
    IO.inspect(Supervisor.start_link(IgnoreTree, self(), name: :tree))
    receive do {:ignored, pid} -> IO.inspect(pid != self()) end
    IO.inspect(Process.whereis(:tree))
  end
end
