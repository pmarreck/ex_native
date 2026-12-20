defmodule NoDirectory do
  def whereis_name(key) do
    IO.inspect({:missing, key})
    :undefined
  end
end

defmodule SelfDirectory do
  def whereis_name(key) do
    IO.inspect({:found, key})
    self()
  end
end

defmodule SelectDirectory do
  defp lookup(name), do: IO.inspect(GenServer.whereis(name) == self())
  defp key do
    IO.puts("key once")
    :worker
  end

  defp choose(flag) do
    directory = if flag, do: NoDirectory, else: SelfDirectory
    lookup({:via, directory, key()})
  end

  def run do
    choose(false)
    choose(true)
  end
end
