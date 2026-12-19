defmodule ClaimDirectory do
  def whereis_name({parent, mode}) do
    case mode do
      :busy -> parent
      :atom -> :unknown
      :tuple -> {:owner, 19}
      :count -> 12
      :race -> if self() == parent, do: :undefined, else: parent
      _ -> :undefined
    end
  end
  def register_name({parent, mode}, owner) do
    send(parent, {:claim, mode, owner == self(), owner != parent})
    case mode do
      :ignore -> :yes
      _ -> :no
    end
  end
  def unregister_name({parent, mode}), do: send(parent, {:released, mode})
end

defmodule ClaimService do
  use GenServer
  @impl true
  def init(parent) do
    send(parent, :initialized)
    :ignore
  end

  defp start(directory, mode) do
    parent = self()
    result = GenServer.start(__MODULE__, parent, name: {:via, directory, {parent, mode}})
    case result do
      {:error, {:already_started, ^parent}} -> IO.puts("taken")
      _ -> IO.inspect(result)
    end
    drain()
  end

  defp drain do
    receive do
      message ->
        IO.inspect(message)
        drain()
    after
      0 -> :ok
    end
  end

  def run do
    start(ClaimDirectory, :busy)
    start(ClaimDirectory, :atom)
    start(ClaimDirectory, :tuple)
    start(ClaimDirectory, :count)
    start(ClaimDirectory, :race)
    start(ClaimDirectory, :lost)
    start(ClaimDirectory, :ignore)
  end
end
