defmodule QueuedUpgrade do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}

  @impl true
  def code_change({:down, 2}, n, amount), do: {:ok, n * 10 + amount}
  def code_change(_, _, _), do: {:error, :unsupported}

  @impl true
  def handle_cast(:increase, n), do: {:noreply, n + 1}

  def run do
    {:ok, pid} = GenServer.start_link(__MODULE__, 4)
    :ok = GenServer.cast(pid, :increase)
    :ok = :sys.suspend(pid)
    :ok = GenServer.cast(pid, :increase)
    IO.inspect(:sys.change_code(pid, __MODULE__, {:down, 2}, 3))
    IO.inspect(:sys.get_state(pid))
    IO.inspect(:sys.change_code(pid, __MODULE__, {:down, 1}, 3))
    IO.inspect(:sys.get_state(pid))
    :ok = :sys.resume(pid)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
