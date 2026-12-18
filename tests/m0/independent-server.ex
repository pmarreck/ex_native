# Replace every generated implementation so the compiler's entire
# expansion of the caller can be compared, including callback metadata.
# tests/project/gen-server/defaults.ex exercises the generated bodies.
defmodule CallbackWorker do
  use GenServer

  def child_spec(arg), do: %{id: __MODULE__, start: {__MODULE__, :start_link, [arg]}}

  @impl GenServer
  def init(value), do: {:ok, value}

  @impl GenServer
  def handle_call(:read, _from, state), do: {:reply, state, state}

  @impl GenServer
  def handle_cast({:set, state}, _old), do: {:noreply, state}

  @impl GenServer
  def handle_info(_message, state), do: {:noreply, state}

  @impl GenServer
  def terminate(_reason, _state), do: :ok

  @impl GenServer
  def code_change(_old, state, _extra), do: {:ok, state}
end
