defmodule UpgradeServer do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}
  @impl true
  def code_change(:old, n, {:add, amount}), do: {:ok, n + amount}
  def code_change(:old, _, :reject), do: {:error, :refused}

  def run do
    {:ok, pid} = GenServer.start_link(__MODULE__, 4)
    IO.inspect(:sys.change_code(pid, __MODULE__, :old, {:add, 9}))
    :ok = :sys.suspend(pid)
    IO.inspect(:sys.change_code(pid, __MODULE__, :old, {:add, 3}, :infinity))
    IO.inspect(:sys.get_state(pid))
    IO.inspect(:sys.change_code(pid, __MODULE__, :old, :reject))
    IO.inspect(:sys.get_state(pid))
    :ok = :sys.resume(pid)
    GenServer.stop(pid)
  end
end
