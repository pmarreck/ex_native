defmodule NativeGenServerTermination.Worker do
  @behaviour GenServer

  def init(observer) do
    Process.flag(:trap_exit, true)
    {:ok, observer}
  end

  def handle_call(:finish, _from, observer), do: {:stop, :normal, :finished, observer}
  def handle_call(:shutdown_call, _from, _observer), do: exit({:shutdown, :call_requested})

  def terminate(reason, observer) do
    send(observer, {:terminated, reason})
  end
end

defmodule NativeGenServerTermination do
  alias NativeGenServerTermination.Worker

  def main do
    {:ok, first} = GenServer.start(Worker, self())
    :ok = GenServer.stop(first)
    receive do {:terminated, :normal} -> IO.puts("default stop terminated") end
    IO.inspect(Process.alive?(first))

    {:ok, second} = GenServer.start(Worker, self())
    :ok = GenServer.stop(second, {:shutdown, :requested})
    receive do {:terminated, {:shutdown, :requested}} -> IO.puts("stop kept tuple reason") end

    {:ok, third} = GenServer.start(Worker, self())
    :ok = GenServer.stop(third, :shutdown, :infinity)
    receive do {:terminated, :shutdown} -> IO.puts("stop accepted explicit timeout") end

    {:ok, fourth} = GenServer.start(Worker, self())
    :finished = GenServer.call(fourth, :finish)
    receive do {:terminated, :normal} -> IO.puts("stop callback ran and returned a reply") end

    {:ok, fifth} = GenServer.start(Worker, self())
    try do
      GenServer.call(fifth, :shutdown_call)
    catch
      :exit, {{:shutdown, :call_requested}, {GenServer, :call, [^fifth, :shutdown_call, 5000]}} ->
        IO.puts("call kept server tuple failure")
    end
    receive do {:terminated, {:shutdown, :call_requested}} -> IO.puts("failed call terminated") end

    observer = self()
    owner = spawn(fn ->
      {:ok, child} = GenServer.start_link(Worker, observer)
      send(observer, {:linked_worker, child})
      receive do :park -> :ok end
    end)
    child = receive do {:linked_worker, pid} when is_pid(pid) -> pid end
    reference = Process.monitor(child)
    true = Process.exit(owner, :shutdown)
    receive do {:terminated, :shutdown} -> IO.puts("trapped parent exit terminated server") end
    receive do
      {:DOWN, ^reference, :process, ^child, :shutdown} -> IO.puts("monitor kept parent reason")
    end

    try do
      GenServer.stop(:unregistered_worker)
    catch
      :exit, {:noproc, {GenServer, :stop, [:unregistered_worker, :normal, :infinity]}} ->
        IO.puts("missing server stop reported")
    end

    try do
      GenServer.stop(observer, :normal, 0)
    catch
      :exit, {:calling_self, {GenServer, :stop, [^observer, :normal, 0]}} ->
        IO.puts("self-stop rejected")
    end
  end
end
