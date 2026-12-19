defmodule MultiCounter do
  use GenServer
  @impl true
  def init(n), do: {:ok, {:idle, n}}
  @impl true
  def handle_call(:next, _, {:idle, n}), do: {:reply, n, {:idle, n + 1}}
  def handle_call(:defer, from, {:idle, n}), do: {:noreply, {:pending, from, n}}
  def handle_call(:release, _, {:pending, from, n}) do
    GenServer.reply(from, :late)
    {:reply, n, {:idle, n + 1}}
  end
  def handle_call(:finish, _, {:idle, n}), do: {:stop, :normal, n}

  def run do
    name = :multi_count
    {:ok, pid} = GenServer.start(__MODULE__, 40, name: name)
    IO.inspect(GenServer.multi_call(name, :next))
    IO.inspect(:gen_server.multi_call([:away, node(), :missing, node()], name, :next))
    IO.inspect(GenServer.multi_call([], name, :next, 5000))
    IO.inspect(GenServer.multi_call([node()], name, :defer, 0))
    IO.inspect(GenServer.call(pid, :release))
    receive do
      _ -> IO.puts("leak")
    after
      0 -> IO.puts("clean")
    end
    IO.inspect(:gen_server.multi_call([node()], name, :finish, :infinity))
    IO.inspect(:gen_server.multi_call(name, :next))
    IO.inspect(GenServer.multi_call([node(), :absent], name, :next))
  end
end
