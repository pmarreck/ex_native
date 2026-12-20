defmodule Worker do
  use GenServer
  def init(value), do: {:ok, {:alias, value}}
  def handle_call(:read, _from, state), do: {:reply, {:alias, state}, state}
end

defmodule :Worker do
  use GenServer
  def init(value), do: {:ok, {:atom, value}}
  def handle_call(:read, _from, state), do: {:reply, {:atom, state}, state}
end

defmodule ServerIdentity do
  def run do
    {:ok, first} = GenServer.start_link(Worker, :Worker)
    {:ok, second} = :gen_server.start_link(:Worker, Worker, [])
    IO.inspect(:gen_server.call(first, :read))
    IO.inspect(GenServer.call(second, :read))
    IO.inspect({GenServer.stop(first), :gen_server.stop(second)})
  end
end
