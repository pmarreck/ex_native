defmodule StopDirectory do
  def whereis_name(:none), do: :undefined
  def whereis_name(pid), do: pid
end

defmodule StopServer do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}

  def run do
    {:ok, first} = GenServer.start(__MODULE__, 1)
    address = {:via, StopDirectory, first}
    IO.inspect(GenServer.stop(address))
    IO.inspect(Process.alive?(first))
    try do
      GenServer.stop(address, :normal)
    catch
      :exit, {:noproc, {GenServer, :stop, [^address, :normal, :infinity]}} -> IO.puts("dead")
      :exit, _ -> IO.puts("wrong dead")
    end
    {:ok, second} = :gen_server.start(__MODULE__, 2, [])
    IO.inspect(:gen_server.stop({:via, StopDirectory, second}, :normal, 5000))
    IO.inspect(Process.alive?(second))
    missing = {:via, StopDirectory, :none}
    try do
      :gen_server.stop(missing)
    catch
      :exit, :noproc -> IO.puts("missing")
      :exit, _ -> IO.puts("wrong missing")
    end
    caller = self()
    own = {:via, StopDirectory, caller}
    try do
      :gen_server.stop(own)
    catch
      :exit, {:calling_self, {:sys, :terminate, [^caller, :normal, :infinity]}} -> IO.puts("system")
      :exit, _ -> IO.puts("wrong system")
    end
    try do
      GenServer.stop(own, :normal, 5000)
    catch
      :exit, {:calling_self, {GenServer, :stop, [^own, :normal, 5000]}} -> IO.puts("self")
      :exit, _ -> IO.puts("wrong self")
    end
  end
end
