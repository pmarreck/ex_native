defmodule FailingServer do
  use GenServer
  @impl GenServer
  def init(arg), do: {:ok, arg}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ready, name: :test_server)
    ref = Process.monitor(pid)
    try do
      GenServer.call(pid, :unhandled)
    catch
      :exit, {{%RuntimeError{message: msg}, [{module, name, arity, _} | _]}, {GenServer, :call, [^pid, :unhandled, 5000]}} ->
        IO.inspect({module, name, arity})
        IO.puts(msg)
      :exit, _reason -> IO.puts("unexpected exit")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {%RuntimeError{message: text}, [_ | _]}} -> IO.puts(text)
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong monitor")
    end
    IO.inspect(Process.alive?(pid))
  end
end

defmodule MatchServer do
  use GenServer
  @impl GenServer
  def init(arg), do: {:ok, arg}
  @impl GenServer
  def handle_call(:boom, _, state) do
    {:ok, n} = state
    {:reply, n, state}
  end

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :bad)
    ref = Process.monitor(pid)
    try do
      GenServer.call(pid, :boom)
    catch
      :exit, {{{:badmatch, term = :bad}, [{MatchServer, :handle_call, 3, _} | _]}, {GenServer, :call, [^pid, :boom, 5000]}} -> IO.inspect({:call, term})
      :exit, _ -> IO.puts("call failed")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {{:badmatch, term = :bad}, [{MatchServer, :handle_call, 3, _} | _]}} -> IO.inspect({:down, term})
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong monitor")
    end
    observe(:unexpected)
  end

  # The caller and monitor discover the value from the failure itself.
  defp observe(initial) do
    {:ok, pid} = :gen_server.start(__MODULE__, initial, [])
    ref = :erlang.monitor(:process, pid)
    try do
      :gen_server.call(pid, :boom)
    catch
      :exit, {{{:badmatch, value}, [_ | _]}, {:gen_server, :call, [^pid, :boom]}} ->
        IO.inspect({:call_value, value})
      :exit, _ -> IO.puts("wrong call value")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {{:badmatch, value}, [_ | _]}} ->
        IO.inspect({:monitor_value, value})
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong monitor value")
    end
  end
end

defmodule RaisingServer do
  use GenServer
  @impl GenServer
  def init(arg), do: {:ok, arg}
  @impl GenServer
  def handle_call(:boom, _, _), do: fail()
  @impl GenServer
  def handle_cast(:fail, _), do: raise("cast failed")
  defp fail, do: raise(ArgumentError, "call failed")

  def run do
    {:ok, pid} = :gen_server.start(__MODULE__, :state, [])
    try do
      :gen_server.call(pid, :boom)
    catch
      :exit, {{%ArgumentError{message: msg}, [{module, name, arity, _} | _]}, {:gen_server, :call, [^pid, :boom]}} ->
        IO.inspect({module, name, arity, msg})
      :exit, _reason -> IO.puts("unexpected exit")
    end
    {:ok, pid2} = GenServer.start(__MODULE__, :state)
    ref = Process.monitor(pid2)
    :ok = :gen_server.cast(pid2, :fail)
    receive do
      {:DOWN, ^ref, :process, ^pid2, {%RuntimeError{message: msg}, [{module, name, arity, _} | _]}} ->
        IO.inspect({module, name, arity, msg})
      {:DOWN, ^ref, :process, ^pid2, _} -> IO.puts("wrong monitor")
    end
  end
end

defmodule ServerCrashes do
  def run do
    FailingServer.run()
    MatchServer.run()
    RaisingServer.run()
    CallbackReturns.run()
  end
end

defmodule CallbackReturns do
  use GenServer
  @impl GenServer
  def init(:invalid), do: throw(:wrong)
  def init(n), do: throw({:ok, n, {:continue, 2}})
  @impl GenServer
  def handle_continue(step, n), do: throw({:noreply, n + step})
  @impl GenServer
  def handle_cast(:done, n), do: throw({:stop, :normal, n})
  def handle_cast(:add, n), do: throw({:noreply, n + 4})
  @impl GenServer
  def handle_info(:inc, n), do: throw({:noreply, n + 8})
  @impl GenServer
  def handle_call(:manual, from, n) do
    :ok = :gen_server.reply(from, n)
    throw({:noreply, n, {:continue, 32}})
  end
  def handle_call(:local, _, n) do
    try do
      throw({:reply, :hidden, {:local, n}})
    catch
      _ -> {:reply, :caught, n}
    end
  end
  def handle_call(:read, _, n), do: answer(n)
  def handle_call(:bad, _, _), do: throw(:wrong)
  def handle_call(:regular, _, n), do: {:reply, n, n}
  defp answer(n), do: throw({:reply, {:read, n}, n + 16})

  def run do
    IO.inspect(:gen_server.start(__MODULE__, :invalid, []))
    {:ok, pid} = :gen_server.start(__MODULE__, 1, [])
    ref = Process.monitor(pid)
    :ok = :gen_server.cast(pid, :add)
    send(pid, :inc)
    IO.inspect(GenServer.call(pid, :read))
    IO.inspect(:gen_server.call(pid, :regular))
    IO.inspect(GenServer.call(pid, :local))
    IO.inspect(:gen_server.call(pid, :manual))
    IO.inspect(:gen_server.call(pid, :regular))
    try do
      GenServer.call(pid, :bad)
    catch
      :exit, {{:bad_return_value, :wrong}, {GenServer, :call, [^pid, :bad, 5000]}} -> IO.puts("bad return")
      :exit, _ -> IO.puts("unexpected exit")
    end
    receive do
      {:DOWN, ^ref, :process, ^pid, {:bad_return_value, :wrong}} -> IO.puts("monitor")
      {:DOWN, ^ref, :process, ^pid, _} -> IO.puts("wrong monitor")
    end
    {:ok, next} = GenServer.start(__MODULE__, 0)
    down = Process.monitor(next)
    :ok = GenServer.cast(next, :done)
    receive do
      {:DOWN, ^down, :process, ^next, reason} -> IO.inspect(reason == :normal)
    end
    {:ok, other} = :gen_server.start(__MODULE__, 0, [])
    watch = Process.monitor(other)
    send(other, :unknown)
    receive do
      {:DOWN, ^watch, :process, ^other, {:function_clause, [{CallbackReturns, :handle_info, [:unknown, 2], _} | _]}} -> IO.puts("function arguments")
      {:DOWN, ^watch, :process, ^other, _} -> IO.puts("wrong frame")
    end
  end
end
