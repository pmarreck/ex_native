defmodule :Worker do
  use GenServer
  def init(value), do: {:ok, value}
  def handle_cast(:change, _state), do: {:noreply, :raw_cast}
  def handle_info(:change, _state), do: {:noreply, :raw_info}
  def handle_call(:read, _from, state), do: {:reply, {:raw, state}, state}
end

defmodule Worker do
  use GenServer
  def init(value), do: {:ok, value}
  def handle_cast(:change, _state), do: {:noreply, :alias_cast}
  def handle_info(:change, _state), do: {:noreply, :alias_info}
  def handle_call(:read, _from, state), do: {:reply, {:alias, state}, state}
end

defmodule RoutingIdentity do
  def run do
    {:ok, a} = :gen_server.start_link({:local, :first_worker}, Worker, :Worker, [])
    {:ok, b} = GenServer.start_link(:Worker, Worker, name: :second_worker)
    :ok = GenServer.cast(:first_worker, :change)
    :ok = :gen_server.cast(:second_worker, :change)
    IO.inspect({:gen_server.call(a, :read), GenServer.call(b, :read)})
    send(a, :change)
    send(b, :change)
    IO.inspect({GenServer.call(a, :read), :gen_server.call(b, :read)})
    IO.inspect({GenServer.stop(a), :gen_server.stop(b)})
  end
end
