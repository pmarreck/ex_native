defmodule NativeMonitorTupleTag do
  use GenServer

  def child_spec(arg), do: %{id: __MODULE__, start: {__MODULE__, :start_link, [arg]}}

  @impl GenServer
  def init(parent) do
    send(parent, :up)
    {:ok, parent}
  end

  @impl GenServer
  def handle_call(_request, _from, parent), do: {:reply, :ok, parent}

  @impl GenServer
  def handle_cast(_request, parent), do: {:noreply, parent}

  @impl GenServer
  def handle_info({:item, _a, _b, _c, data}, parent) do
    send(parent, {:handled, String.upcase(data)})
    {:noreply, parent}
  end

  def handle_info(:stop, parent), do: {:stop, :normal, parent}
  def handle_info(_, parent), do: {:noreply, parent}

  @impl GenServer
  def terminate(_reason, _parent), do: :ok

  @impl GenServer
  def code_change(_old, parent, _extra), do: {:ok, parent}

  def main do
    {:ok, pid} = GenServer.start(__MODULE__, self())
    receive do :up -> :ok end
    send(pid, {:item, 1, 2, 3, "x"})
    receive do {:handled, value} -> IO.puts(value) end
    {worker, ref} = spawn_monitor(fn -> :ok end)
    receive do {:DOWN, ^ref, :process, ^worker, :normal} -> IO.puts("worker down") end
    server_ref = Process.monitor(pid)
    send(pid, :stop)
    receive do {:DOWN, ^server_ref, :process, ^pid, :normal} -> IO.puts("server down") end
  end
end
