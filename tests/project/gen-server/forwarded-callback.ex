defmodule FirstForwardedCallback do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:first, label}}
end

defmodule SecondForwardedCallback do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:second, label}}
end

defmodule ForwardCallback do
  defp choose(flag) do
    if flag, do: FirstForwardedCallback, else: SecondForwardedCallback
  end

  defp start(module, label) do
    {:ok, pid} = GenServer.start(module, label)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end

  defp forward(module, label), do: start(module, label)

  defp check(flag) do
    forward(choose(flag), FirstForwardedCallback)
    forward(if(flag, do: FirstForwardedCallback, else: SecondForwardedCallback), SecondForwardedCallback)
    selected = if flag, do: FirstForwardedCallback, else: SecondForwardedCallback
    forward(selected, SecondForwardedCallback)
  end

  def run do
    check(true)
    check(false)
  end
end
