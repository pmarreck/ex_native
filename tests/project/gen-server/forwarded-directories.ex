defmodule ForwardDirectory do
  def whereis_name(key), do: :global.whereis_name(key)
  def register_name(key, pid), do: :global.register_name(key, pid)
  def unregister_name(key), do: :global.unregister_name(key)
end

defmodule SecondDirectory do
  def whereis_name(key), do: :global.whereis_name({:second, key})
  def register_name(key, pid), do: :global.register_name({:second, key}, pid)
  def unregister_name(key), do: :global.unregister_name({:second, key})
end

defmodule AddressStart do
  use GenServer

  def init(value), do: {:ok, value}
  defp open(address) do
    first = address
    second = first
    GenServer.start(__MODULE__, 42, name: second)
  end
  defp key do
    IO.puts("key once")
    :worker
  end
  defp choose(provider), do: relay({:via, provider, key()})
  defp relay(address) do
    alias_address = address
    open(alias_address)
  end
  defp duplicate(address), do: :gen_server.start_link(address, __MODULE__, 42, [])

  def run do
    IO.inspect(ForwardDirectory)
    first = {:via, ForwardDirectory, :worker}
    {:ok, left} = relay(first)
    {:ok, right} = choose(SecondDirectory)
    IO.inspect(left != right)
    IO.inspect(:global.whereis_name(:worker) == left)
    IO.inspect(:global.whereis_name({:second, :worker}) == right)
    {:error, {:already_started, owner}} = duplicate(first)
    IO.inspect(owner == left)
    IO.inspect(GenServer.stop(left))
    IO.inspect(:gen_server.stop(right))
  end
end
