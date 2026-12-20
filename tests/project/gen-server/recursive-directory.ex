defmodule FirstRoute do
  def whereis_name(_), do: self()
end

defmodule BackupRoute do
  def whereis_name(_), do: :undefined
end

defmodule RecursiveRoute do
  defp route(0, provider, key), do: {:via, provider, key}
  defp route(n, provider, key), do: bounce(n - 1, key, provider)
  defp bounce(n, key, provider), do: route(n, provider, key)
  defp receiver(name), do: GenServer.whereis(name) == self()
  defp query(provider, key), do: receiver(bounce(1, key, provider))
  def run do
    IO.inspect(bounce(1, FirstRoute, BackupRoute))
    IO.inspect(query(FirstRoute, FirstRoute))
    IO.inspect(query(BackupRoute, BackupRoute))
  end
end
