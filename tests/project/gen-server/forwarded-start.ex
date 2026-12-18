defmodule Callback do
  use GenServer

  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_call(:state, _from, state), do: {:reply, state, state}
end

defmodule ForwardedStart do
  def run do
    {:ok, first} = start(Callback, Callback)
    IO.inspect(GenServer.call(first, :state))
    :ok = :gen_server.stop(first)
    {:ok, second} = named(Callback, Callback, Callback)
    IO.inspect(:gen_server.call(second, :state))
    IO.inspect(Process.whereis(Callback) == second)
    :ok = GenServer.stop(second)
  end

  defp start(data, module), do: launch(module, data)
  defp launch(module, data), do: GenServer.start_link(module, data)
  defp named(name, module, data), do: :gen_server.start({:local, name}, module, data, [])
end
