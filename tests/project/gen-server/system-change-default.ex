defmodule NoUpgrade do
  use GenServer
  @impl true
  def init(arg), do: {:ok, arg}
  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :a)
    :ok = :sys.suspend(pid)
    IO.inspect(:sys.change_code(pid, __MODULE__, :v1, :b))
    IO.inspect(:sys.get_state(pid))
    :ok = :sys.resume(pid)
    GenServer.stop(pid)
  end
end
