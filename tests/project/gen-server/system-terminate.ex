defmodule TerminationOrder do
  use GenServer
  @impl GenServer
  def init(owner), do: {:ok, {owner, 0}}
  @impl GenServer
  def handle_cast(:inc, {owner, n}), do: {:noreply, {owner, n + 1}}
  @impl GenServer
  def terminate(reason, {owner, n}) do
    send(owner, {:terminating, reason, n})
    receive do
      :release -> :ok
    end
  end

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, self(), name: :ending)
    ref = Process.monitor(pid)
    :ok = GenServer.cast(pid, :inc)
    :ok = :sys.suspend(pid)
    :ok = GenServer.cast(pid, :inc)
    IO.inspect(:sys.terminate(:ending, {:shutdown, :done}, 5000))
    receive do
      {:terminating, {:shutdown, :done}, n} when is_integer(n) -> IO.inspect({{:shutdown, :done}, n})
    end
    IO.inspect(Process.alive?(pid))
    send(pid, :release)
    receive do
      {:DOWN, ^ref, :process, ^pid, {:shutdown, :done}} -> IO.inspect({:shutdown, :done})
    end
    try do
      :sys.terminate(:ending, :normal)
    catch
      :exit, {:noproc, {:sys, :terminate, [:ending, :normal]}} -> IO.puts("missing")
    end
    try do
      :sys.terminate(self(), :normal, 100)
    catch
      :exit, {:calling_self, {:sys, :terminate, [caller, :normal, 100]}} -> IO.inspect(caller == self())
    end
  end
end
