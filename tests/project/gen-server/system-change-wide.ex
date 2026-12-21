defmodule UpgradeShape do
  use GenServer
  @impl true
  def init(_), do: {:ok, :empty}
  @impl true
  def code_change(:v1, :empty, extra), do: {:ok, {:entry, extra}}
  def code_change(:v2, {:entry, n}, extra), do: {:ok, {:entry, n + extra}}
  def code_change(_, _, _), do: {:error, :refused}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    :ok = :sys.suspend(pid)
    IO.inspect(:sys.change_code(pid, __MODULE__, :v1, 3))
    IO.inspect(:sys.get_state(pid))
    IO.inspect(:sys.change_code(pid, __MODULE__, :v2, 4))
    IO.inspect(:sys.get_state(pid))
    :ok = :sys.resume(pid)
    GenServer.stop(pid)
  end
end
