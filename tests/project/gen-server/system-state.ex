defmodule SystemWorker do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}
  @impl GenServer
  def handle_cast(:inc, n), do: {:noreply, n + 1}
  def handle_cast(:hold, n) do
    receive do
      :release -> {:noreply, n}
    end
  end
  @impl GenServer
  def handle_info(_, n), do: {:noreply, n - 1}
end

defmodule StateClient do
  def run do
    {:ok, pid} = GenServer.start_link(SystemWorker, 41, name: :reading)
    IO.inspect(:sys.get_state(pid))
    :gen_server.cast(pid, :inc)
    IO.inspect(:sys.get_state(:reading, :infinity))
    send(pid, :get_state)
    IO.inspect(:sys.get_state(pid, 5000))
    :ok = GenServer.cast(pid, :hold)
    try do
      :sys.get_state(:reading, 0)
    catch
      :exit, {:timeout, {:sys, :get_state, [:reading, 0]}} -> IO.puts("timeout")
    end
    send(pid, :release)
    IO.inspect(:sys.get_state(pid))
    receive do
      _ -> IO.puts("leaked reply")
    after
      0 -> IO.puts("clean")
    end
    :ok = :gen_server.stop(pid)
    try do
      :sys.get_state(:reading)
    catch
      :exit, {:noproc, {:sys, :get_state, [:reading]}} -> IO.puts("missing")
    end
    try do
      :sys.get_state(self(), 10)
    catch
      :exit, {:calling_self, {:sys, :get_state, [caller, 10]}} -> IO.inspect(caller == self())
    end
  end
end
