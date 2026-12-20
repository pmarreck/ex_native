defmodule LeftDirectory do
  def whereis_name(key) do
    IO.inspect(key)
    self()
  end
end

defmodule RightDirectory do
  def whereis_name(key) do
    IO.inspect(key)
    :undefined
  end
end

defmodule DirectoryRoles do
  alias LeftDirectory, as: Selected

  defp lookup(name), do: IO.inspect(GenServer.whereis(name) == self())
  defp choose(flag) do
    data = if flag, do: Selected, else: RightDirectory
    provider =
      case flag do
        true ->
          IO.inspect(RightDirectory)
          Selected
        _ -> RightDirectory
      end
    saved = provider
    lookup({:via, saved, data})
    IO.inspect({:via, Selected, RightDirectory})
  end
  def run do
    choose(true)
    choose(false)
  end
end
