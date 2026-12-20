defmodule ExitWorker do
  use GenServer
  def init(:refuse), do: reject()

  def init(:recover) do
    try do
      exit({:caught, "not a startup error"})
    catch
      :exit, _ -> {:ok, :ready}
    end
  end

  defp reject, do: exit({:shutdown, 73})
end

defmodule ExitStart do
  def run do
    Process.flag(:trap_exit, true)
    IO.inspect(:gen_server.start_monitor(ExitWorker, :refuse, []))
    IO.inspect(GenServer.start_link(ExitWorker, :refuse, name: :service))
    IO.inspect(Process.whereis(:service))
    {:ok, pid} = GenServer.start(ExitWorker, :recover, name: :service)
    IO.inspect(Process.whereis(:service) == pid)
    IO.inspect(GenServer.stop(pid))
    IO.inspect(Process.whereis(:service))
  end
end
