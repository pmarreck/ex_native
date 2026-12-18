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
  end
end
