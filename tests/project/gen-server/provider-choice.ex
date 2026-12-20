defmodule OnlineBook do
  def whereis_name(:worker), do: self()
end

defmodule OfflineBook do
  def whereis_name(:worker), do: :undefined
end

defmodule PickBook do
  defp provider(flag) do
    IO.puts("provider")
    if flag, do: OnlineBook, else: OfflineBook
  end

  defp by_label(label) do
    case label do
      OnlineBook -> OfflineBook
      _ -> OnlineBook
    end
  end

  defp key do
    IO.puts("key")
    :worker
  end

  defp query(flag) do
    IO.inspect(GenServer.whereis({:via, provider(flag), key()}) == self())
  end

  defp lookup(label) do
    name = {:via, by_label(label), :worker}
    IO.inspect(GenServer.whereis(name) == self())
  end

  def run do
    query(true)
    query(false)
    lookup(OnlineBook)
    lookup(OfflineBook)
  end
end
