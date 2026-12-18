defmodule QueuedReplace do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}

  def run do
    {:ok, pid} = GenServer.start_link(__MODULE__, 21)
    :ok = :sys.suspend(pid)
    parent = self()
    block = fn _ ->
      send(parent, {:entered, self()})
      receive do
        :release -> {:changed, 42}
      end
    end
    try do
      :sys.replace_state(pid, block, 0)
    catch
      :exit, {:timeout, {:sys, {:replace_state, fun}, [server, 0]}} ->
        IO.inspect({server == pid, is_function(fun, 1)})
    end
    receive do
      {:entered, worker} -> IO.inspect(worker == pid)
    end
    send(pid, :release)
    IO.inspect(:sys.get_state(pid))
    receive do
      _ -> IO.puts("late reply")
    after
      0 -> IO.puts("empty")
    end
    :ok = :sys.resume(pid)
    :ok = GenServer.stop(pid)
  end
end
