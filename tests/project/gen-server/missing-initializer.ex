defmodule Worker do
  use GenServer
  def init(value), do: {:ok, value}
end

defmodule AbsentServer do
  def run do
    Process.flag(:trap_exit, true)
    check(GenServer.start_link(:Worker, :alias_value))
    check(:gen_server.start(:Worker, :raw_value, []))
  end
  defp check({:error, {:undef, frame}}), do: IO.inspect(frame)
  defp check({:ok, pid}), do: GenServer.stop(pid)
  defp check(other), do: IO.inspect(other)
end
