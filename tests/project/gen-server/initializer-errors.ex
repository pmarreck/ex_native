defmodule CrashService do
  use GenServer

  def init(:raise), do: fail()
  def init(:exit), do: exit({:shutdown, 42})
  def init(state), do: {:ok, state}

  defp fail, do: raise("init failed")
end

defmodule CrashStart do
  def run do
    Process.flag(:trap_exit, true)
    report(GenServer.start_link(CrashService, :raise, name: :service))
    IO.inspect(Process.whereis(:service))
    report(:gen_server.start({:local, :service}, CrashService, :raise, []))
    IO.inspect(Process.whereis(:service))
    report(:gen_server.start_monitor(CrashService, :raise, []))
    IO.inspect(GenServer.start(CrashService, :exit))
    IO.inspect(:gen_server.start_link(CrashService, :exit, []))
  end

  defp report(result) do
    case result do
      {:error, {%RuntimeError{message: reason}, [{CrashService, :fail, 0, _} | _]}} ->
        IO.inspect(reason)
      _ ->
        IO.puts("wrong reason or stack")
    end
  end
end
