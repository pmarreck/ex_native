defmodule FirstOrderedCallback do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:first, label}}
end

defmodule SecondOrderedCallback do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:second, label}}
end

defmodule CallbackOrder do
  defp choose(flag) do
    IO.puts("module")
    if flag, do: FirstOrderedCallback, else: SecondOrderedCallback
  end

  defp initial do
    IO.puts("argument")
    :ready
  end

  defp name do
    IO.puts("name")
    :local_callback
  end

  defp timeout do
    IO.puts("timeout")
    :infinity
  end

  defp finish({:ok, pid}) do
    IO.inspect({Process.whereis(:local_callback) == pid, :sys.get_state(pid)})
    GenServer.stop(pid)
  end

  defp starts(flag) do
    finish(GenServer.start_link(choose(flag), initial(), timeout: timeout(), name: name()))
    finish(GenServer.start(choose(flag), initial(), name: name(), timeout: timeout()))
    finish(:gen_server.start_link({:local, name()}, choose(flag), initial(), timeout: timeout()))
  end

  def run do
    starts(true)
    starts(false)
  end
end
