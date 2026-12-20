defmodule ForwardDirectory do
  def whereis_name(key), do: :global.whereis_name(key)
  def register_name(key, pid), do: :global.register_name(key, pid)
  def unregister_name(key), do: :global.unregister_name(key)
end

defmodule MixedNames do
  use GenServer
  def init(value), do: {:ok, value}
  def handle_call(:read, _, value), do: {:reply, value, value}

  defp key(value) do
    IO.inspect(value)
    value
  end
  defp start(address, value), do: GenServer.start(__MODULE__, value, name: address)
  defp query(address) do
    IO.inspect(is_pid(GenServer.whereis(address)))
    IO.inspect(:gen_server.call(address, :read))
    IO.inspect(GenServer.stop(address))
    IO.inspect(GenServer.whereis(address))
  end

  defp check(n) do
    name =
      case n do
        0 -> :local_worker
        1 -> {:global, key(:global_worker)}
        _ -> {:via, ForwardDirectory, key(:via_worker)}
      end
    {:ok, pid} = start(name, n)
    {:error, {:already_started, ^pid}} = start(name, 99)
    query(name)
  end

  def run do
    check(0)
    check(1)
    check(2)
  end
end
