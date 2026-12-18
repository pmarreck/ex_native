defmodule PausedCounter do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}
  @impl GenServer
  def handle_cast(:add, n), do: {:noreply, n + 1}
  @impl GenServer
  def handle_info(:double, n), do: {:noreply, n * 2}
end

defmodule PauseClient do
  def run do
    {:ok, pid} = GenServer.start(PausedCounter, 20, name: :paused)
    :ok = :sys.suspend(pid)
    :ok = :sys.suspend(:paused, :infinity)
    :ok = GenServer.cast(pid, :add)
    send(pid, :double)
    IO.inspect(:sys.get_state(pid))
    :ok = :sys.resume(:paused)
    IO.inspect(:sys.get_state(pid))
    :ok = :sys.resume(pid, 5000)
    :ok = :sys.suspend(:paused)
    :ok = :gen_server.stop(pid)
    IO.inspect(Process.whereis(:paused))
    try do
      :sys.resume(:paused, 5)
    catch
      :exit, {:noproc, {:sys, :resume, [:paused, 5]}} -> IO.puts("missing")
    end
  end
end
