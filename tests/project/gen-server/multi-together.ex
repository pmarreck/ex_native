defmodule MultiTogether do
  use GenServer
  @impl true
  def init(_), do: {:ok, :ready}
  @impl true
  def handle_call(:together, from, :ready), do: {:noreply, {:waiting, from}}
  def handle_call(:together, _, {:waiting, first}) do
    :ok = GenServer.reply(first, :first)
    {:reply, :second, :ready}
  end

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, 1, name: :multi_together)
    # Neither call can complete until the server receives the second.
    nodes = [node(), :unreachable, node()]
    IO.inspect(GenServer.multi_call(nodes, :multi_together, :together))
    IO.inspect(:gen_server.multi_call(nodes, :multi_together, :together, :infinity))
    :ok = GenServer.stop(pid)
  end
end
