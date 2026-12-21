defmodule TaggedStack do
  use GenServer
  @impl true
  def init(_), do: {:ok, :empty}
  @impl true
  def handle_cast({:push, value}, state), do: {:noreply, {:entry, value, state}}
  def handle_cast(:reset, _), do: {:noreply, {:entry, :marker, :empty}}
  @impl true
  def handle_call(:pop, _, {:entry, value, state}), do: {:reply, value, state}
  def handle_call(:pop, _, :empty), do: {:reply, :empty, :empty}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    GenServer.cast(pid, {:push, 1})
    GenServer.cast(pid, :reset)
    GenServer.cast(pid, {:push, 2})
    GenServer.cast(pid, {:push, 3})
    IO.inspect(:sys.get_state(pid))
    IO.inspect(GenServer.call(pid, :pop))
    IO.inspect(GenServer.call(pid, :pop))
    IO.inspect(GenServer.call(pid, :pop))
    IO.inspect(GenServer.call(pid, :pop))
    GenServer.stop(pid)
  end
end
