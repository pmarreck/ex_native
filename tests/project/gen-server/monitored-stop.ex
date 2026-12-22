defmodule LifecycleCrash do
  use GenServer
  @impl GenServer
  def init(:raise), do: raise("bad init")
  def init(_), do: {:ok, :done}

  @impl GenServer
  def terminate(_reason, :done), do: raise("bad stop")

  def run do
    case GenServer.start(__MODULE__, :raise) do
      {:error, {%RuntimeError{message: reason}, [{__MODULE__, :init, 1, _} | tail]}} ->
        IO.inspect({reason, tail === [
          {:gen_server, :init_it, 2, [file: ~c"gen_server.erl", line: 2276]},
          {:gen_server, :init_it, 6, [file: ~c"gen_server.erl", line: 2236]},
          {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
        ]})
      _ -> IO.puts("wrong startup")
    end
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    ref = Process.monitor(pid)
    try do
      GenServer.stop(pid)
    catch
      :exit, {{%RuntimeError{message: text}, [{__MODULE__, :terminate, 2, _} | tail]}, {GenServer, :stop, [^pid, :normal, :infinity]}} ->
        IO.inspect({:stop, text, tail === shutdown()})
      :exit, _ -> IO.puts("wrong exit")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {%RuntimeError{message: text}, [{__MODULE__, :terminate, 2, _} | tail]}} ->
        IO.inspect({:down, text, tail === shutdown()})
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong stop reason")
    end
    {:ok, other} = :gen_server.start(__MODULE__, :ok, [])
    try do
      :gen_server.stop(other)
    catch
      :exit, {%RuntimeError{message: text}, [{__MODULE__, :terminate, 2, _} | tail]} ->
        IO.inspect({:bare_stop, text, tail === shutdown()})
      :exit, _ -> IO.puts("wrong bare exit")
    end
  end

  defp shutdown do
    [
      {:gen_server, :try_terminate, 3, [file: ~c"gen_server.erl", line: 2482]},
      {:gen_server, :terminate, 9, [file: ~c"gen_server.erl", line: 2733]},
      {:proc_lib, :init_p_do_apply, 3, [file: ~c"proc_lib.erl", line: 333]}
    ]
  end
end

defmodule TerminateExit do
  use GenServer
  @impl GenServer
  def init(:failed), do: exit(:shutdown)
  def init(state), do: {:ok, state}
  @impl GenServer
  def terminate(_, :throw), do: throw(:ignored)
  def terminate(_, :exit), do: exit(:shutdown)
  def terminate(_, :normal), do: exit(:normal)
  def terminate(_, :tuple), do: exit({:shutdown, :requested})
  def terminate(_, :abnormal), do: exit(:gone)
  def terminate(_, :helper), do: fail_stop()

  defp fail_stop, do: :erlang.exit({:helper_exit, 73})

  defp stop(state) do
    {:ok, pid} = GenServer.start(__MODULE__, state)
    ref = Process.monitor(pid)
    try do
      :gen_server.stop(pid)
      IO.inspect({state, :stopped})
    catch
      :exit, reason -> IO.inspect({state, :exit, reason})
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, reason} -> IO.inspect({state, :down, reason})
    end
  end

  def run do
    IO.inspect({:startup_exit, GenServer.start(__MODULE__, :failed)})
    {pid, ref} = spawn_monitor(fn -> exit({:shutdown, 1}) end)
    receive do
      {:DOWN, ^ref, :process, ^pid, reason} -> IO.inspect({:plain_exit, reason})
    end
    try do
      exit(:caught)
    catch
      :exit, reason -> IO.inspect({:caught_exit, reason})
    end
    stop(:throw)
    stop(:exit)
    stop(:normal)
    stop(:tuple)
    stop(:helper)
    stop(:abnormal)
  end
end
