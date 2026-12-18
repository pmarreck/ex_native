defmodule Widening do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}
  @impl GenServer
  def handle_cast(:wrap, _), do: {:noreply, {:wrapped, 42}}
end

defmodule OtherState do
  use GenServer
  @impl GenServer
  def init(_), do: {:ok, %{value: 23}}
end

defmodule WideClient do
  defp query(pid), do: :sys.get_state(pid)
  def run do
    {:ok, pid} = GenServer.start_link(Widening, 41)
    {:ok, other} = :gen_server.start(OtherState, 4, [])
    IO.inspect(query(pid))
    :ok = GenServer.cast(pid, :wrap)
    IO.inspect(query(pid))
    IO.inspect(query(other))
    :ok = GenServer.stop(pid)
    :ok = :gen_server.stop(other)
  end
end
