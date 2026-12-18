defmodule WidenedReplace do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}
  @impl GenServer
  def handle_cast(:nil_state, _), do: {:noreply, nil}

  def run do
    {:ok, pid} = GenServer.start_link(__MODULE__, 1)
    :ok = GenServer.cast(pid, :nil_state)
    IO.inspect(:sys.replace_state(pid, fn s -> s end))
    IO.inspect(:sys.replace_state(pid, fn _ -> {:new, 9} end))
    IO.inspect(:sys.get_state(pid))
    IO.inspect(:sys.replace_state(pid, fn s -> s end))
    :ok = GenServer.stop(pid)
  end
end
