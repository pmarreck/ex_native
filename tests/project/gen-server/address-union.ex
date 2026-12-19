defmodule AddressUnion do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}
  @impl true
  def handle_call(:read, _, n), do: {:reply, n, n + 1}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, 1, name: :service)
    :yes = :global.register_name(node(), pid)
    for target <- [:service, pid, {:service, node()}, {:global, node()}] do
      IO.inspect(GenServer.call(target, :read))
    end
    remove({:global, node()})
    :ok = GenServer.stop(pid)
  end

  defp remove(address) do
    GenServer.call(address, :read, timeout())
  catch
    :exit, {:noproc, {GenServer, :call, [^address, :read, 5000]}} -> IO.puts("released")
  end

  defp timeout do
    :ok = :global.unregister_name(node())
    5000
  end
end
