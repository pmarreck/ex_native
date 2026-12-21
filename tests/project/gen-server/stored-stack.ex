defmodule StoredStack do
  use GenServer
  @impl true
  def init(_), do: {:ok, :empty}
  @impl true
  def handle_cast({:push, n}, stack), do: {:noreply, {:entry, n, stack}}
  @impl true
  def handle_call(:pop, _, {:entry, n, previous}), do: {:reply, n, previous}
  def handle_call(:pop, _, :empty), do: {:reply, :empty, :empty}

  defp push(_, 0), do: :ok
  defp push(pid, n) do
    GenServer.cast(pid, {:push, n})
    push(pid, n - 1)
  end

  defp drain(_, 0), do: :ok
  defp drain(pid, n) do
    value = GenServer.call(pid, :pop)
    true = value == 41 - n
    drain(pid, n - 1)
  end

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    push(pid, 40)
    saved = :sys.get_state(pid)
    index = %{saved => :present}
    table = :ets.new(:states, [:set])
    true = :ets.insert(table, {:saved, saved})
    IO.inspect(:maps.get(:sys.get_state(pid), index))
    drain(pid, 40)
    IO.inspect(:maps.is_key(:sys.get_state(pid), index))
    [{:saved, {:entry, n, _} = restored}] = :ets.lookup(table, :saved)
    IO.inspect({n, :maps.get(restored, index)})
    true = :ets.delete(table, :saved)
    IO.inspect(:ets.lookup(table, :saved))
    true = :ets.delete(table)
    IO.inspect(GenServer.call(pid, :pop))
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
