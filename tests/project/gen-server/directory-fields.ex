defmodule Directory do
  def whereis_name(key) do
    IO.inspect(key)
    self()
  end
end

defmodule Unknown do
  def whereis_name(_), do: :undefined
end

defmodule DirectoryFields do
  defp lookup(name), do: IO.inspect(GenServer.whereis(name) == self())

  defp choose(flag) do
    index =
      with {_, provider} <- {Directory, Directory},
           true <- flag do
        provider
      else
        _ -> Unknown
      end
    lookup({:via, index, Directory})

    name =
      with [{:ok, via, _}] <- [{:ok, {:via, Directory, Directory}, Directory}],
           false <- flag do
        via
      else
        _ -> {:via, Unknown, Unknown}
      end
    lookup(name)

    with saved <- Directory, true <- flag do
      lookup({:via, saved, Directory})
    else
      _ -> IO.inspect(Directory)
    end
  end

  def run do
    {key, [provider]} = {Directory, [Directory]}
    lookup({:via, provider, key})
    choose(true)
    choose(false)
  end
end
