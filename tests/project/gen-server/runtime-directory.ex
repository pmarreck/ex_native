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

defmodule SelectStart do
  use GenServer
  def init(value), do: {:ok, value}
  def handle_call(:read, _, value), do: {:reply, value, value}

  defp mark(value) do
    IO.inspect(value)
    value
  end

  defp open(name), do: :gen_server.start_link(name, __MODULE__, mark(20), [])

  defp start(flag, elixir) do
    directory = if flag, do: ForwardDirectory, else: SecondDirectory
    if elixir do
      GenServer.start_link(__MODULE__, mark(10), timeout: mark(5000), name: {:via, directory, mark(:worker)})
    else
      open({:via, directory, mark(:worker)})
    end
  end

  defp lookup(flag) do
    directory = if flag, do: ForwardDirectory, else: SecondDirectory
    IO.inspect(GenServer.call({:via, directory, :worker}, :read))
  end

  defp round_trip(first) do
    {:ok, left} = start(true, first)
    {:ok, right} = start(false, not first)
    lookup(false)
    lookup(true)
    IO.inspect(GenServer.stop(left))
    IO.inspect(:gen_server.stop(right))
    IO.inspect(:global.whereis_name(:worker))
    IO.inspect(:global.whereis_name({:second, :worker}))
  end

  def run do
    round_trip(true)
    round_trip(false)
  end
end
