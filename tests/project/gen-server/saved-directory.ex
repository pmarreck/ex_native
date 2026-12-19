defmodule SavedDirectory do
  def whereis_name({pid, :found}), do: pid
  def whereis_name({_, :missing}), do: :undefined
end

defmodule SavedClient do
  defp key do
    IO.puts("made key")
    {self(), :found}
  end

  defp find(directory) do
    addr = {:via, directory, key()}
    copy = addr
    IO.inspect(GenServer.whereis(copy) == self())
    IO.inspect(GenServer.whereis(addr) == self())
  end

  def run do
    find(SavedDirectory)
    saved = {:via, SavedDirectory, {self(), :missing}}
    IO.inspect(GenServer.whereis(saved))
    saved = self()
    IO.inspect(GenServer.whereis(saved) == self())
    data = {:via, SavedDirectory, :data}
    IO.inspect(elem(data, 1))
    {:ok, _} = Registry.start_link(keys: :unique, name: :directory)
    name = {:via, Registry, {:directory, :example}}
    IO.inspect(GenServer.whereis(name))
    {:ok, _} = Registry.register(:directory, :example, 42)
    IO.inspect(GenServer.whereis(name) == self())
  end
end
