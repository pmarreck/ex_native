defmodule GlobalUpgrade do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}
  @impl true
  def handle_cast(:tag, n) when is_integer(n), do: {:noreply, {:t, n}}
  def handle_cast(:tag, state), do: {:noreply, state}
  @impl true
  def code_change(_, state, _), do: state
  @impl true
  def handle_call(:read, _, state), do: {:reply, state, state}

  defp change(pid, flag) do
    extra = if flag, do: 1, else: :a
    IO.inspect(:sys.change_code(pid, __MODULE__, :old, extra))
  end
  def run do
    {:ok, pid} = GenServer.start(__MODULE__, 5, name: {:global, {:code_change, 1}})
    GenServer.cast(pid, :tag)
    :ok = :sys.suspend(pid)
    change({:global, {:code_change, 1}}, true)
    change({:global, {:code_change, 1}}, false)
    :ok = :sys.resume(pid)
    IO.inspect(:sys.get_state(pid))
    IO.inspect(GenServer.call(pid, :read))
    GenServer.stop(pid)
  end
end
