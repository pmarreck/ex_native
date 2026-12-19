defmodule WatchedServer do
  @behaviour :gen_server
  @impl true
  def init(:blocked) do
    receive do
      :release -> {:ok, 1}
    end
  end
  def init(:ignore), do: :ignore
  def init(:reject), do: {:error, :refused}
  def init(:soon), do: {:ok, :soon, {:continue, :finish}}
  def init(n), do: {:ok, n}
  @impl true
  def handle_continue(:finish, state), do: {:stop, :normal, state}
  @impl true
  def handle_call(:get, _, n), do: {:reply, n, n}
  @impl true
  def handle_cast(_, state), do: {:noreply, state}
end

defmodule WatchClient do
  def run do
    IO.inspect(:gen_server.start_monitor(WatchedServer, :ignore, []))
    IO.inspect(:gen_server.start_monitor(WatchedServer, :reject, []))
    {:ok, {pid, ref}} = :gen_server.start_monitor({:local, :watch}, WatchedServer, 42, [])
    IO.inspect({is_pid(pid), is_reference(ref), GenServer.call(pid, :get)})
    {:error, {:already_started, ^pid}} = :gen_server.start_monitor({:local, :watch}, WatchedServer, 7, [])
    :ok = :gen_server.stop(pid)
    # Keep this DOWN queued while the failed starts clean up their own monitors.
    IO.inspect(:gen_server.start_monitor(WatchedServer, :reject, []))
    IO.inspect(:gen_server.start_monitor({:local, :watch}, WatchedServer, :blocked, timeout: 0))
    IO.inspect(:erlang.whereis(:watch))
    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} -> IO.puts("normal")
    end
    {:ok, {early, monitor}} = :gen_server.start_monitor(WatchedServer, :soon, [])
    receive do
      {:DOWN, ^monitor, :process, ^early, :normal} -> IO.puts("early")
    end
    receive do
      {:DOWN, _, :process, _, _} -> IO.puts("unexpected monitor")
    after
      0 -> IO.puts("clean")
    end
  end
end
