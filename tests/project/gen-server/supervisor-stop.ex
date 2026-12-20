defmodule StopChild do
  use GenServer
  def start_link(parent), do: GenServer.start_link(__MODULE__, parent)
  def init(parent) do
    Process.flag(:trap_exit, true)
    send(parent, {:ready, self()})
    {:ok, parent}
  end
  def terminate(reason, parent), do: send(parent, {:terminating, self(), reason})
end

defmodule StopSupervisor do
  def run do
    Process.flag(:trap_exit, true)
    {:ok, root} = Supervisor.start_link([{StopChild, self()}], strategy: :one_for_one, name: :stop_supervisor)
    child = receive do {:ready, pid} -> pid end
    IO.inspect(Supervisor.stop(:stop_supervisor, :shutdown, 5000))
    IO.inspect({Process.whereis(:stop_supervisor), Process.alive?(root), Process.alive?(child)})
    receive do {:terminating, ^child, reason} -> IO.inspect(reason) end
    receive do {:EXIT, ^root, reason} -> IO.inspect(reason) end
    {:ok, second} = Supervisor.start_link([], strategy: :one_for_one)
    IO.inspect(Supervisor.stop(second, {:shutdown, :requested}))
    receive do {:EXIT, ^second, reason} -> IO.inspect(reason) end
    {:ok, third} = Supervisor.start_link([], strategy: :one_for_one)
    IO.inspect(Supervisor.stop(third))
    receive do {:EXIT, ^third, reason} -> IO.inspect(reason) end
  end
end
