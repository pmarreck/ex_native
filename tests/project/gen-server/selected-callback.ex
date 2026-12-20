defmodule FirstCallback do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:first, label}}
end

defmodule SecondCallback do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:second, label}}
end

defmodule SelectServer do
  defp callback(flag) do
    IO.puts("callback")
    if flag, do: FirstCallback, else: SecondCallback
  end

  defp argument do
    IO.puts("argument")
    FirstCallback
  end

  defp address do
    IO.puts("address")
    {:local, :worker}
  end

  defp start(flag) do
    {:ok, left} = GenServer.start(callback(flag), argument())
    IO.inspect(:sys.get_state(left))
    GenServer.stop(left)
    {:ok, right} = :gen_server.start(address(), callback(flag), argument(), [])
    IO.inspect(:sys.get_state(right))
    :gen_server.stop(right)
    {:ok, a} = GenServer.start(if(flag, do: FirstCallback, else: SecondCallback), FirstCallback)
    IO.inspect(:sys.get_state(a))
    GenServer.stop(a)
    selected = if flag, do: FirstCallback, else: SecondCallback
    {:ok, b} = :gen_server.start({:local, :worker}, selected, SecondCallback, [])
    IO.inspect(:sys.get_state(b))
    :gen_server.stop(b)
  end

  def run do
    start(true)
    start(false)
  end
end
