defmodule OptionalTree do
  use Supervisor

  def init({parent, enabled}) do
    send(parent, {:init, self(), Process.whereis(:tree)})
    if enabled do
      Supervisor.init([], strategy: :one_for_one)
    else
      :ignore
    end
  end
end

defmodule StartOptional do
  def run do
    IO.inspect(start(false))
    receive do {:init, pid, owner} -> IO.inspect({pid == owner, Process.alive?(pid)}) end
    IO.inspect(Process.whereis(:tree))
    {:ok, root} = start(true)
    receive do {:init, pid, owner} -> IO.inspect({pid == root, owner == root}) end
    IO.inspect(Supervisor.stop(root))
    IO.inspect(Process.whereis(:tree))
  end

  defp start(enabled) do
    Supervisor.start_link(OptionalTree, {self(), enabled}, name: :tree)
  end
end
