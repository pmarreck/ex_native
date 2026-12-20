defmodule :WorkerTree do
  def init(parent) do
    send(parent, {:raw, self()})
    {:ok, {%{}, []}}
  end
end

defmodule WorkerTree do
  def init({parent, marker}) do
    send(parent, {:named, self(), Process.whereis(:tree), marker})
    {:ok, {%{strategy: :one_for_one}, []}}
  end
end

defmodule StartErlang do
  def run do
    {:ok, root} = :supervisor.start_link({:local, :tree}, WorkerTree, {self(), WorkerTree})
    receive do
      {:named, pid, registered, marker} ->
        IO.inspect({pid == root, registered == root, marker})
    end
    {:error, {:already_started, existing}} = :supervisor.start_link({:local, :tree}, WorkerTree, {self(), :ignored})
    IO.inspect(existing == root)
    receive do {:named, _, _, _} -> IO.puts("unexpected") after 0 -> IO.puts("once") end
    IO.inspect(:gen_server.stop(root))
    IO.inspect(Process.whereis(:tree))

    {:ok, raw} = :supervisor.start_link(:WorkerTree, self())
    receive do {:raw, pid} -> IO.inspect(pid == raw) end
    IO.inspect(:gen_server.stop(raw))
  end
end
