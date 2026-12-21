defmodule UpgradeTimer do
  use GenServer
  @impl true
  def init(caller), do: {:ok, {caller, 3}}
  @impl true
  def handle_cast(:wait, {caller, _} = state) do
    send(caller, :ready)
    receive do
      :release -> {:noreply, state, 0}
    end
  end
  @impl true
  def handle_info(:timeout, {caller, n} = state) do
    send(caller, {:expired, n})
    {:noreply, state}
  end
  @impl true
  def code_change(_, {caller, n}, delta), do: {:ok, {caller, n + delta}}

  def run do
    {:ok, pid} = GenServer.start_link(__MODULE__, self())
    GenServer.cast(pid, :wait)
    receive do
      :ready -> :ok
    end
    # Queue suspension before the callback can arm its zero timeout.
    try do
      :sys.suspend(pid, 0)
    catch
      :exit, {:timeout, _} -> IO.puts("queued")
    end
    send(pid, :release)
    IO.inspect(:sys.change_code(pid, __MODULE__, :old, 2))
    :ok = :sys.resume(pid)
    receive do
      {:expired, value} -> IO.inspect(value)
    end
    GenServer.stop(pid)
  end
end
