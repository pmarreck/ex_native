defmodule ReplaceWorker do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}
  @impl GenServer
  def handle_cast(:inc, n), do: {:noreply, n + 1}
end

defmodule ReplaceClient do
  def run do
    {:ok, pid} = GenServer.start_link(ReplaceWorker, 40, name: :changing)
    :ok = :sys.suspend(pid)
    :ok = GenServer.cast(pid, :inc)
    parent = self()
    add = fn n ->
      send(parent, {:ran, self()})
      n + 2
    end
    IO.inspect(:sys.replace_state(:changing, add, :infinity))
    receive do
      {:ran, worker} -> IO.inspect(worker == pid)
    after
      0 -> IO.puts("missing")
    end
    IO.inspect(:sys.get_state(pid))
    :ok = :sys.resume(pid)
    IO.inspect(:sys.replace_state(pid, &double/1))
    :ok = GenServer.stop(pid)
    try do
      :sys.replace_state(:changing, add)
    catch
      :exit, {:noproc, {:sys, {:replace_state, f}, [:changing]}} -> IO.inspect(is_function(f, 1))
    end
  end

  def double(n), do: n * 2
end
