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
  defp key do
    IO.puts("key once")
    :worker
  end

  defp choose(flag) do
    directory = if flag, do: NoDirectory, else: SelfDirectory
    IO.inspect(GenServer.whereis({:via, directory, key()}) == self())
  end

  def run do
    choose(false)
    choose(true)
  end
end
