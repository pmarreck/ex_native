defmodule RestartTimeout do
  use GenServer
  def start_link(owner), do: GenServer.start_link(__MODULE__, owner)
  @impl GenServer
  def init(owner) do
    Process.flag(:trap_exit, true)
    send(owner, {:started, self()})
    {:ok, :running}
  end

  def run do
    # Compare the link and monitor signals with the same Logger policy.
    :ok = :logger.set_primary_config(:level, :none)
    Process.flag(:trap_exit, true)
    {:ok, root} = Supervisor.start_link([
      %{id: :first, start: {__MODULE__, :start_link, [self()]}},
      %{id: :wide, start: {__MODULE__, :start_link, [self()]}, shutdown: 4294967296},
      %{id: :last, start: {__MODULE__, :start_link, [self()]}}
    ], strategy: :one_for_all)
    first = ready()
    wide = ready()
    last = ready()
    a = Process.monitor(first)
    b = Process.monitor(wide)
    GenServer.stop(last)
    receive do
      {:EXIT, ^root, {:timeout_value, [{:supervisor, :shutdown, 1, _} | _]}} -> IO.puts("timeout_value")
    end
    result(a)
    result(b)
  end

  defp ready do
    receive do
      {:started, pid} when is_pid(pid) -> pid
    end
  end
  defp result(ref) do
    receive do
      {:DOWN, ^ref, :process, _, :shutdown} -> IO.puts("shutdown")
      {:DOWN, ^ref, :process, _, {:timeout_value, _}} -> IO.puts("timeout_value")
      {:DOWN, ^ref, :process, _, _} -> IO.puts("other")
    end
  end
end
