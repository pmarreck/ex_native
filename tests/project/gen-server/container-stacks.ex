defmodule TupleStack do
  use GenServer
  @impl true
  def init(_), do: {:ok, :empty}
  @impl true
  def handle_cast({:push, n}, stack), do: {:noreply, {:entry, {n, stack}}}
  @impl true
  def handle_call(:pop, _, {:entry, {n, previous}}), do: {:reply, n, previous}
  def handle_call(:pop, _, :empty), do: {:reply, :empty, :empty}
end

defmodule ListStack do
  use GenServer
  @impl true
  def init(_), do: {:ok, :empty}
  @impl true
  def handle_cast({:push, n}, stack), do: {:noreply, [{n, stack}]}
  @impl true
  def handle_call(:pop, _, [{n, previous}]), do: {:reply, n, previous}
  def handle_call(:pop, _, :empty), do: {:reply, :empty, :empty}
end

defmodule ContainerStacks do
  defp push(_, _, 0), do: :ok
  defp push(left, right, n) do
    GenServer.cast(left, {:push, n})
    GenServer.cast(right, {:push, -n})
    push(left, right, n - 1)
  end

  defp drain(_, _, 0), do: :ok
  defp drain(left, right, n) do
    expected = 41 - n
    true = GenServer.call(left, :pop) == expected
    true = GenServer.call(right, :pop) == -expected
    drain(left, right, n - 1)
  end

  def run do
    {:ok, left} = GenServer.start(TupleStack, :ok)
    {:ok, right} = GenServer.start(ListStack, :ok)
    push(left, right, 40)
    drain(left, right, 40)
    IO.inspect({:sys.get_state(left), :sys.get_state(right)})
    GenServer.stop(right)
    GenServer.stop(left)
  end
end
