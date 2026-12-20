defmodule StartForwarded do
  use GenServer

  def init(value) do
    IO.inspect(value)
    {:ok, value}
  end

  defp start(name), do: GenServer.start_link(__MODULE__, :started, name: name)
  defp raw(name), do: :gen_server.start(name, __MODULE__, :raw, [])
  defp key do
    IO.puts("key once")
    {:service, 7}
  end

  def run do
    address = {:global, key()}
    {:ok, pid} = start(address)
    IO.inspect(GenServer.whereis(address) == pid)
    {:error, {:already_started, owner}} = raw(address)
    IO.inspect(owner == pid)
    IO.inspect(GenServer.stop(pid))
    IO.inspect(GenServer.whereis(address))
    {:ok, local} = raw({:local, :service})
    {:ok, global} = raw({:global, :service})
    IO.inspect(Process.whereis(:service) == local)
    IO.inspect(:global.whereis_name(:service) == global)
    IO.inspect(:gen_server.stop(local))
    IO.inspect(:gen_server.stop(global))
    IO.inspect({Process.whereis(:service), :global.whereis_name(:service)})
  end
end
