defmodule AbsentDirectory do
  def whereis_name(_), do: :undefined
end

defmodule MissClient do
  defp ask(address) do
    IO.inspect(GenServer.whereis(address))
    try do
      GenServer.call(address, :read)
    catch
      :exit, {:noproc, {GenServer, :call, [given, :read, 5000]}} -> IO.inspect(given == address)
    end
    try do
      :gen_server.call(address, :read)
    catch
      :exit, {:noproc, {:gen_server, :call, [given, :read]}} -> IO.inspect(given == address)
    end
    try do
      GenServer.stop(address)
    catch
      :exit, {:noproc, {GenServer, :stop, [given, :normal, :infinity]}} -> IO.inspect(given == address)
    end
  end
  defp key do
    IO.puts("key once")
    :absent
  end
  def run do
    ask({:via, AbsentDirectory, key()})
  end
end
