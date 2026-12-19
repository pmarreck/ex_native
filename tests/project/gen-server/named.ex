defmodule NamedServer do
  use GenServer
  @impl true
  def init({key, action}) do
    IO.inspect(Registry.whereis_name({:services, key}) == self())
    case action do
      :ignore -> :ignore
      :reject -> {:error, :refused}
      _ -> {:ok, action}
    end
  end
  @impl true
  def handle_call(:read, _, state), do: {:reply, state, state}

  defp name do
    IO.puts("made name")
    {:services, :cache}
  end

  def run do
    {:ok, _} = Registry.start_link(keys: :unique, name: :services, partitions: 2)
    target = {:via, Registry, name()}
    other = target
    IO.inspect(GenServer.start_link(__MODULE__, {:cache, :ignore}, name: other))
    IO.inspect(Registry.lookup(:services, :cache))
    IO.inspect(:gen_server.start(target, __MODULE__, {:cache, :reject}, []))
    IO.inspect(Registry.lookup(:services, :cache))
    {:ok, pid} = GenServer.start(__MODULE__, {:cache, 42}, name: {:via, Registry, {:services, :cache, :info}})
    IO.inspect(Registry.lookup(:services, :cache) == [{pid, :info}])
    {:error, {:already_started, ^pid}} = :gen_server.start_link({:via, Registry, {:services, :cache}}, __MODULE__, {:cache, :ignore}, [])
    server = other
    IO.inspect(:gen_server.call(server, :read))
    :ok = GenServer.stop(server)
    {:ok, {next, ref}} = :gen_server.start_monitor(other, __MODULE__, {:cache, 43}, [])
    IO.inspect(GenServer.call(server, :read))
    :ok = :gen_server.stop(server)
    receive do
      {:DOWN, ^ref, :process, ^next, :normal} -> IO.puts("stopped")
    end
    IO.inspect(GenServer.whereis(server))
  end
end
