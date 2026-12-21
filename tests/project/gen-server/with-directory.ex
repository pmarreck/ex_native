defmodule LocalIndex do
  def whereis_name(key) do
    IO.inspect(key)
    self()
  end
end

defmodule EmptyIndex do
  def whereis_name(key) do
    IO.inspect(key)
    :undefined
  end
end

defmodule WithDirectory do
  defp lookup(address), do: IO.inspect(GenServer.whereis(address) == self())

  defp choose(flag) do
    index =
      with true <- flag do
        IO.inspect(EmptyIndex)
        LocalIndex
      else
        _ -> EmptyIndex
      end
    lookup({:via, index, LocalIndex})

    address =
      with false <- flag do
        {:via, LocalIndex, EmptyIndex}
      else
        _ -> {:via, EmptyIndex, LocalIndex}
      end
    lookup(address)
  end

  def run do
    choose(true)
    choose(false)
    lookup({:via, LocalIndex, EmptyIndex})
  end
end
