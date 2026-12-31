defmodule CallbackWorker do
  use GenServer
  def init(:ready), do: {:ok, :ready}

  # Define every callback so the standalone expansion checks the same
  # worker on both compilers. The application test also runs the defaults.
  def child_spec(arg), do: %{id: __MODULE__, start: {__MODULE__, :start_link, [arg]}}
  def handle_call(:read, _from, state), do: {:reply, state, state}
  def handle_cast({:set, state}, _old), do: {:noreply, state}
  def handle_info(_message, state), do: {:noreply, state}
  def terminate(_reason, _state), do: :ok
  def code_change(_old, state, _extra), do: {:ok, state}
end

defmodule CallbackTrace do
  defp trace(stage) do
    raise ArgumentError, "collect"
  rescue
    ArgumentError ->
      for {__MODULE__, name, arity, info} <- __STACKTRACE__ do
        IO.inspect({stage, name, arity, info[:line]})
      end
      :ok
  end

  def start(:normal, []) do
    trace(:start)
    {:ok, root} = Supervisor.start_link(__MODULE__, :root)
    {:ok, root, :ready}
  end

  def init(:root) do
    trace(:init)
    Supervisor.init([
      %{id: :worker, start: {__MODULE__, :start_link, []}}
    ], strategy: :one_for_one)
  end

  def start_link do
    trace(:child)
    GenServer.start_link(CallbackWorker, :ready)
  end

  def prep_stop(:ready) do
    trace(:prepare)
    :prepared
  end

  def stop(:prepared) do
    trace(:stop)
    trace(:last)
  end

  defp cycle do
    trace(:caller)
    {:ok, _} = Application.ensure_all_started(:callback_trace)
    :ok = Application.stop(:callback_trace)
  end

  def main do
    :ok = cycle()
    IO.puts("completed")
  end
end
