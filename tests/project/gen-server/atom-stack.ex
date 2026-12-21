defmodule AtomStack do
  use GenServer
  @impl true
  def init(_), do: {:ok, :empty}
  @impl true
  def handle_cast({:push, n}, stack), do: {:noreply, %{top: n, rest: stack}}
  @impl true
  def handle_call(:pop, _, %{top: n, rest: previous}), do: {:reply, n, previous}
  def handle_call(:pop, _, :empty), do: {:reply, :empty, :empty}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    GenServer.cast(pid, {:push, :first})
    GenServer.cast(pid, {:push, :second})
    IO.inspect(GenServer.call(pid, :pop))
    IO.inspect(GenServer.call(pid, :pop))
    IO.inspect(GenServer.call(pid, :pop))
    GenServer.stop(pid)
  end
end
