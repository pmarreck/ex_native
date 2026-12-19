defmodule BroadcastCounter do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}
  @impl true
  def handle_cast({:add, value}, n), do: {:noreply, n + value}
  @impl true
  def handle_call(:get, _, n), do: {:reply, n, n}

  def run do
    name = :broadcast_counter
    {:ok, pid} = GenServer.start(__MODULE__, 10, name: name)
    IO.inspect(GenServer.abcast(name, {:add, 1}))
    IO.inspect(:gen_server.abcast(name, {:add, 3}))
    IO.inspect(GenServer.call(pid, :get))
    only_here = [node(), :missing, node()]
    IO.inspect(:gen_server.abcast(only_here, name, {:add, 10}))
    IO.inspect(GenServer.abcast([], name, {:add, 100}))
    IO.inspect(GenServer.abcast([:elsewhere, node()], name, {:add, 8}))
    IO.inspect(:gen_server.call(pid, :get))
    :ok = GenServer.stop(pid)
    IO.inspect(:gen_server.abcast(name, :ignored))
  end
end
