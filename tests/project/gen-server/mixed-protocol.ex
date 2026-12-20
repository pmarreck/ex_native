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

defmodule ChooseProtocol do
  use GenServer

  def init(value), do: {:ok, value}
  def handle_call(:read, _, value), do: {:reply, value, value}

  defp mark(value) do
    IO.inspect(value)
    value
  end

  defp open(name, value), do: :gen_server.start(name, __MODULE__, value, [])
  defp launch(id) do
    dir = if id == 2, do: ForwardDirectory, else: SecondDirectory
    name =
      case id do
        0 -> {:local, mark(:worker)}
        1 -> {:global, mark(:worker)}
        _ -> {:via, dir, mark(:worker)}
      end
    {:ok, pid} = open(name, mark(id))
    {:error, {:already_started, ^pid}} = open(name, -1)
    IO.inspect(:gen_server.call(pid, :read))
    IO.inspect(Process.whereis(:worker) == pid)
    IO.inspect(:global.whereis_name(:worker) == pid)
    IO.inspect(:global.whereis_name({:second, :worker}) == pid)
    IO.inspect(:gen_server.stop(pid))
  end

  def run do
    launch(0)
    launch(1)
    launch(2)
    launch(3)
  end
end
