defmodule GlobalService do
  use GenServer
  @impl true
  def init(key) do
    true = GenServer.whereis({:global, key}) == self()
    if key == :ignore, do: :ignore, else: {:ok, 0}
  end
  @impl true
  def handle_call(:read, _, state), do: {:reply, state, state}
  @impl true
  def handle_cast(:bump, state), do: {:noreply, state + 1}

  defp make_key do
    IO.puts("made key")
    {:service, 7}
  end

  def run do
    address = {:global, make_key()}
    name = address
    IO.inspect(GenServer.whereis(name))
    missing = :gen_server.send_request({:global, :missing}, :read)
    IO.inspect(:gen_server.wait_response(missing, :infinity))
    :ignore = GenServer.start(__MODULE__, :ignore, name: {:global, :ignore})
    IO.inspect(:global.whereis_name(:ignore))
    {:ok, pid} = GenServer.start_link(__MODULE__, {:service, 7}, name: name)
    IO.inspect(GenServer.whereis(name) == pid)
    {:error, {:already_started, ^pid}} = :gen_server.start({:global, {:service, 7}}, __MODULE__, :other, [])
    IO.puts("duplicate")
    req = :gen_server.send_request(address, :read, :label, :gen_server.reqids_new())
    {{:reply, 0}, :label, rest} = :gen_server.receive_response(req, :infinity, true)
    IO.inspect(:gen_server.reqids_size(rest))
    :ok = GenServer.cast(name, :bump)
    IO.inspect(:gen_server.call(name, :read))
    :ok = :gen_server.cast({:global, {:service, 7}}, :bump)
    IO.inspect(GenServer.call(name, :read))
    :ok = GenServer.stop(name)
    IO.inspect(GenServer.whereis(name))
    {:ok, {fresh, ref}} = :gen_server.start_monitor(name, __MODULE__, {:service, 7}, [])
    :ok = :gen_server.stop(name)
    receive do
      {:DOWN, ^ref, :process, ^fresh, :normal} -> IO.puts("stopped")
    end
    try do
      GenServer.call(name, :read)
    catch
      :exit, reason -> IO.inspect(reason)
    end
    try do
      :gen_server.call(name, :read)
    catch
      :exit, reason -> IO.inspect(reason)
    end
  end
end
