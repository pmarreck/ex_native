defmodule LookupServer do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}
  @impl GenServer
  def handle_call(:get, _, n), do: {:reply, n, n}

  def run do
    IO.inspect(GenServer.whereis(:lookup_server))
    {:ok, pid} = :gen_server.start({:local, :lookup_server}, __MODULE__, 42, [])
    IO.inspect(GenServer.whereis(pid) == pid)
    IO.inspect(GenServer.whereis(:lookup_server) == pid)
    IO.inspect(GenServer.whereis({:lookup_server, node()}) == pid)
    IO.inspect(GenServer.whereis({:lookup_server, :elsewhere}))
    IO.inspect(GenServer.call(GenServer.whereis(:lookup_server), :get))
    :ok = :gen_server.stop(pid)
    IO.inspect(GenServer.whereis(pid) == pid)
    IO.inspect(GenServer.whereis(:lookup_server))
    IO.inspect(:erlang.whereis(:lookup_server))
  end
end
