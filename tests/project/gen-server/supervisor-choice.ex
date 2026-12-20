defmodule :ChoiceTree do
  def init({parent, marker}) do
    send(parent, {:raw, self(), Process.whereis(:chosen), marker})
    {:ok, {%{}, []}}
  end
end

defmodule ChoiceTree do
  use Supervisor
  @impl true
  def init({parent, marker}) do
    send(parent, {:alias, self(), Process.whereis(:chosen), marker})
    Supervisor.init([], strategy: :one_for_one)
  end
end

defmodule ChooseTree do
  defp callback(flag) do
    IO.puts("callback")
    if flag, do: ChoiceTree, else: :ChoiceTree
  end

  defp input do
    IO.puts("input")
    {self(), ChoiceTree}
  end

  defp name do
    IO.puts("name")
    :chosen
  end

  defp address do
    IO.puts("address")
    {:local, :chosen}
  end

  defp stop({:ok, root}) do
    receive do
      {tag, pid, owner, marker} -> IO.inspect({tag, pid == root, owner == root, marker})
    end
    Supervisor.stop(root)
  end

  defp start(flag) do
    stop(Supervisor.start_link(callback(flag), input(), name: name()))
    stop(:supervisor.start_link(address(), callback(flag), input()))
    stop(:supervisor.start_link({:local, name()}, ChoiceTree, input()))
  end

  def run do
    start(true)
    start(false)
  end
end
