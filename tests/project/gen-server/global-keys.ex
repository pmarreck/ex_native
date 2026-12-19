defmodule GlobalKeys do
  def run do
    Process.register(self(), :server)
    key = {:service, [1, 2]}
    {pid, ref} = spawn_monitor(fn -> receive do :finish -> :ok end end)
    IO.inspect(:global.register_name(:server, pid))
    IO.inspect({Process.whereis(:server) == self(), :global.whereis_name(:server) == pid})
    IO.inspect(:global.register_name(:server, self()))
    :ok = :global.unregister_name(:server)
    :ok = :global.unregister_name(:server)
    IO.inspect(:global.whereis_name(:server))
    :yes = :global.register_name(key, pid)
    IO.inspect({:global.whereis_name({:service, [1.0, 2]}) == :undefined, :global.whereis_name({:service, [1, 2]}) == pid})
    send(pid, :finish)
    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} -> :ok
    end
    IO.inspect(:global.whereis_name(key))
    IO.inspect(:global.register_name(key, self()))
    IO.inspect(:global.whereis_name(key) == self())
    :ok = :global.unregister_name(key)
    IO.inspect(:global.register_name(key, pid))
    IO.inspect(:global.whereis_name(key))
    try do
      :global.register_name(key, :bad)
    catch
      :error, :function_clause -> IO.puts("invalid owner")
    end
  end
end
