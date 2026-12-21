defmodule Counter do
  use GenServer
  @impl true
  def init(name), do: {:ok, {:counter, name}}
end

defmodule Backup do
  use GenServer
  @impl true
  def init(name), do: {:ok, {:backup, name}}
end

defmodule CallbackFields do
  defp select(flag) do
    with %{modules: [provider]} <- %{ignored: Counter, modules: [Counter]},
         true <- flag do
      provider
    else
      _ -> Backup
    end
  end

  defp start(flag) do
    %{argument: arg, callback: module} = %{callback: select(flag), argument: Counter}
    {:ok, pid} = GenServer.start(module, arg)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end

  def run do
    start(true)
    start(false)
  end
end
