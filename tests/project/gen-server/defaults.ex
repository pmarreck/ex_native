defmodule Counter.Custom do
  use GenServer, id: :ignored, shutdown: 100, id: (IO.puts("chosen at compile time"); :custom), restart: :temporary
  @impl GenServer
  def init(x), do: {:ok, x}
end

defmodule Counter.Worker do
  use GenServer

  @impl GenServer
  def init(total), do: {:ok, total}
  @impl GenServer
  def handle_call(:state, _from, total), do: {:reply, total, total}
  @impl GenServer
  def handle_cast({:add, n}, total), do: {:noreply, total + n}
end

defmodule Counter do
  alias Counter.Worker

  def metadata do
    %{id: id, start: {module, name, [arg]}} = Worker.child_spec(:sample)
    IO.inspect({id, module, name, arg})
    %{id: custom_id, restart: restart, shutdown: timeout} = Counter.Custom.child_spec(:sample)
    IO.inspect({custom_id, restart, timeout})
    %{id: repeated} = Counter.Custom.child_spec(:again)
    IO.inspect(repeated)
    IO.inspect(Worker.code_change(0, 9, :extra))
    IO.inspect(Worker.terminate(:normal, 9))
  end

  def main do
    {:ok, pid} = GenServer.start(Worker, 5)
    IO.inspect(GenServer.call(pid, :state))
    :ok = GenServer.cast(pid, {:add, 2})
    IO.inspect(GenServer.call(pid, :state))
    IO.inspect(GenServer.stop(pid))
  end
end
