defmodule RegisteredServer do
  use GenServer
  @impl true
  def init(n) do
    {:ok, _} = Registry.register(:directory, :counter, :value)
    {:ok, n}
  end
  @impl true
  def handle_cast(:inc, n), do: {:noreply, n + 1}
  @impl true
  def handle_call(:read, _, n), do: {:reply, n, n}

  def run do
    {:ok, _} = Registry.start_link(keys: :unique, name: :directory)
    server = {:via, Registry, {:directory, :counter}}
    IO.inspect(GenServer.cast(server, :inc))
    {:ok, pid} = GenServer.start(__MODULE__, 40)
    IO.inspect(GenServer.whereis(server) == pid)
    :ok = GenServer.cast(server, :inc)
    :ok = :gen_server.cast(server, :inc)
    IO.inspect(GenServer.call(server, :read))
    IO.inspect(:gen_server.call(server, :read))
    :ok = GenServer.stop(pid)
    IO.inspect(GenServer.whereis(server))
    try do
      Registry.send({:directory, :counter}, :gone)
    catch
      :error, :badarg -> IO.puts("unregistered")
    end
  end
end
