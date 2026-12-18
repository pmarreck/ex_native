defmodule Interop.Worker do
  use GenServer

  @impl GenServer
  def init(n), do: {:ok, n}
  @impl GenServer
  def handle_cast({:add, n}, state), do: {:noreply, state + n}
  @impl GenServer
  def handle_call(:read, _, state), do: {:reply, state, state}
  def handle_call(:manual, from, state) do
    :ok = :gen_server.reply(from, state)
    {:noreply, state}
  end
end

defmodule Interop do
  alias Interop.Worker

  defp register(pid) do
    true = Process.register(pid, :lookup)
    5000
  end

  defp name do
    IO.puts("registration")
    :by_function
  end

  defp argument do
    IO.puts("initializer")
    1
  end

  def main do
    {:ok, lookup} = :gen_server.start(Worker, 17, [])
    IO.inspect(:gen_server.call(:lookup, :read, register(lookup)))
    :ok = :gen_server.stop(lookup)

    {:ok, by_function} = :gen_server.start_link({:local, name()}, Worker, argument(), [])
    :ok = GenServer.stop(by_function)

    {:error, {:already_started, :undefined}} = :gen_server.start({:local, :undefined}, Worker, 9, [])
    {:ok, unnamed} = GenServer.start(Worker, 0, name: nil)
    nil = Process.whereis(nil)
    {:ok, named_nil} = :gen_server.start({:local, nil}, Worker, 42, [])
    ^named_nil = Process.whereis(nil)
    IO.inspect(:gen_server.call(nil, :read))
    :ok = GenServer.stop(unnamed)
    :ok = :gen_server.stop(named_nil)

    {:ok, ordered} = :gen_server.start({:local, (IO.puts("name"); :ordered)}, Worker, (IO.puts("arg"); 5), [])
    :ok = :gen_server.stop(ordered)

    {:ok, pid} = :gen_server.start_link({:local, :counter}, Worker, 10, [])
    {:error, {:already_started, ^pid}} = :gen_server.start({:local, :counter}, Worker, 0, [])
    :ok = GenServer.cast(:counter, {:add, 2})
    IO.inspect(:gen_server.call(pid, :read))
    :ok = :gen_server.cast(pid, {:add, 3})
    IO.inspect(GenServer.call(:counter, :manual))
    IO.inspect(:gen_server.call(:counter, :read, :infinity))
    :ok = :gen_server.stop(pid)
    IO.inspect(Process.alive?(pid))
    {:ok, again} = GenServer.start(Worker, 7)
    IO.inspect(:gen_server.call(again, :manual, 5000))
    IO.inspect(:gen_server.stop(again, :shutdown, :infinity))
    IO.inspect(:gen_server.cast(:counter, {:add, 1}))

    try do
      :gen_server.call(:counter, :read)
    catch
      :exit, {:noproc, {:gen_server, :call, [:counter, :read]}} -> IO.puts("missing")
    end

    try do
      :gen_server.call(:counter, :read, 50)
    catch
      :exit, {:noproc, {:gen_server, :call, [:counter, :read, 50]}} -> IO.puts("explicit")
    end

    caller = self()
    try do
      :gen_server.stop(caller)
    catch
      :exit, {:calling_self, {:sys, :terminate, [^caller, :normal, :infinity]}} -> IO.puts("self stop")
    end

    Process.register(caller, :observer)
    try do
      :gen_server.stop(:observer, :shutdown, 10)
    catch
      :exit, {:calling_self, {:sys, :terminate, [^caller, :shutdown, 10]}} -> IO.puts("named self stop")
    end

    try do
      :gen_server.stop(:counter, :noproc, :infinity)
      IO.puts("unexpected success")
    catch
      :exit, :noproc -> IO.puts("missing by name")
    end

    try do
      GenServer.stop(pid, :noproc)
      IO.puts("unexpected success")
    catch
      :exit, {:noproc, {GenServer, :stop, [^pid, :noproc, :infinity]}} -> IO.puts("missing by pid")
    end

    try do
      :gen_server.call(caller, :read)
    catch
      :exit, {:calling_self, {:gen_server, :call, [^caller, :read]}} -> IO.puts("self")
    end

    try do
      :gen_server.stop(:counter)
    catch
      :exit, :noproc -> IO.puts("already stopped")
    end
  end
end
