defmodule PickLeft do
  use GenServer
  @impl true
  def init(key), do: {:ok, {:left, key}}
end

defmodule PickRight do
  use GenServer
  @impl true
  def init(key), do: {:ok, {:right, key}}
end

defmodule WithCallback do
  defp choose(value) do
    with :left <- value do
      IO.inspect(PickRight)
      PickLeft
    else
      _ -> PickRight
    end
  end

  defp start(flag) do
    {:ok, pid} = GenServer.start(choose(flag), PickLeft)
    IO.inspect(:sys.get_state(pid))
    :ok = GenServer.stop(pid)
  end

  def run do
    start(:left)
    start(:right)
  end
end
