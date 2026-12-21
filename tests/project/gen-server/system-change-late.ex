defmodule LateUpgrade do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}

  @impl true
  def code_change(_, n, caller) do
    send(caller, {:entered, self()})
    receive do
      :release -> {:ok, n + 1}
    end
  end

  def run do
    {:ok, pid} = GenServer.start_link(__MODULE__, 41)
    :ok = :sys.suspend(pid)
    try do
      :sys.change_code(pid, __MODULE__, :v1, self(), 0)
    catch
      :exit, {:timeout, {:sys, :change_code, [target, mod, :v1, caller, 0]}} ->
        IO.inspect({target == pid, mod == __MODULE__, caller == self()})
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
