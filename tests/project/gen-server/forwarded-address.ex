defmodule AddressClient do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}
  @impl true
  def handle_call(:read, _, state), do: {:reply, state, state}
  @impl true
  def handle_cast(:add, state), do: {:noreply, state + 1}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, 5, name: :service)
    :yes = :global.register_name(:service, pid)
    for target <- [{:service, node()}, {:global, :service}] do
      via_pair(target)
    end
    via_pair({:global, :service})
    :ok = :gen_server.stop({:service, node()})
    failures({:service, node()})
    failures({:global, :service})
    failures({:service, :other@host})
    {:ok, next} = GenServer.start(__MODULE__, 9)
    :yes = :global.register_name({:service, 2}, next)
    via_pair({:global, {:service, 2}})
    stop({:global, {:service, 2}})
  end

  defp via_pair(server) do
    :ok = GenServer.cast(server, :add)
    IO.inspect(:gen_server.call(server, :read))
    :ok = :gen_server.cast(server, :add)
    IO.inspect(GenServer.call(server, :read))
    IO.inspect(:sys.get_state(server))
  end

  defp stop(server), do: IO.inspect(GenServer.stop(server))
  defp failures(server) do
    :ok = GenServer.cast(server, :add)
    error(fn -> GenServer.call(server, :read) end)
    error(fn -> :gen_server.call(server, :read) end)
    error(fn -> GenServer.stop(server) end)
    error(fn -> :gen_server.stop(server) end)
    error(fn -> :sys.get_state(server) end)
  end

  defp error(fun) do
    fun.()
    IO.puts("unexpected")
  catch
    :error, :badarg -> IO.puts("badarg")
    :exit, {reason, {_, _, [server | _]}} -> IO.inspect({reason, server})
    :exit, reason -> IO.inspect(reason)
  end
end
