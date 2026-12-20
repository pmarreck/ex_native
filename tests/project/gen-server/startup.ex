defmodule NativeGenServerStartup.Worker do
  @behaviour GenServer

  def init({observer, mode}) do
    send(observer, {:init_finished, self(), mode})

    case mode do
      :ready -> {:ok, 10}
      :ignore -> :ignore
      :stop -> {:stop, :bad_start}
      :error -> {:error, :rejected}
      _ -> {:error, :unknown_mode}
    end
  end
end

defmodule NativeGenServerStartup do
  alias NativeGenServerStartup.Worker

  def main do
    Process.flag(:trap_exit, true)
    caller = self()
    IO.inspect(GenServer.start(Worker, {caller, :unknown}))
    IO.inspect(Process.alive?(initialized(:unknown)))
    name = :exnative_genserver_start

    {:ok, linked} = GenServer.start_link(Worker, {caller, :ready}, name: name)
    IO.inspect(initialized(:ready) == linked)
    IO.inspect(Process.whereis(name) == linked)
    {:error, {:already_started, same}} = GenServer.start_link(Worker, {caller, :ready}, name: name)
    IO.inspect(same == linked)
    assert_no_initializer()

    Process.exit(linked, :kill)
    receive do {:EXIT, ^linked, :killed} -> IO.inspect(:killed) end
    nil = Process.whereis(name)
    IO.inspect(nil)

    :ignore = GenServer.start_link(Worker, {caller, :ignore}, name: name)
    IO.inspect(:ignore)
    IO.inspect(Process.alive?(initialized(:ignore)))
    nil = Process.whereis(name)
    IO.inspect(nil)

    {:error, :bad_start} = GenServer.start_link(Worker, {caller, :stop}, name: name)
    IO.inspect({:error, :bad_start})
    IO.inspect(Process.alive?(initialized(:stop)))
    nil = Process.whereis(name)
    IO.inspect(nil)

    {:error, :rejected} = GenServer.start_link(Worker, {caller, :error}, name: name)
    IO.inspect({:error, :rejected})
    IO.inspect(Process.alive?(initialized(:error)))
    nil = Process.whereis(name)
    IO.inspect(nil)

    :ignore = GenServer.start_link(Worker, {caller, :ignore})
    IO.inspect(:ignore)
    IO.inspect(Process.alive?(initialized(:ignore)))

    {:error, {:already_started, :undefined}} = GenServer.start(Worker, {caller, :ready}, name: :undefined)
    IO.inspect({:error, {:already_started, :undefined}})
    assert_no_initializer()

    {:ok, named} = GenServer.start(Worker, {caller, :ready}, name: false)
    IO.inspect(initialized(:ready) == named)
    IO.inspect(Process.whereis(false) == named)
    reference = Process.monitor(named)
    Process.exit(named, :kill)
    receive do {:DOWN, ^reference, :process, ^named, :killed} -> IO.inspect(:killed) end

    {:ok, unlinked} = GenServer.start(Worker, {caller, :ready})
    IO.inspect(initialized(:ready) == unlinked)
    reference = Process.monitor(unlinked)
    Process.exit(unlinked, :kill)
    receive do {:DOWN, ^reference, :process, ^unlinked, :killed} -> IO.inspect(:killed) end

    receive do
      {:EXIT, ^unlinked, _reason} -> IO.puts("unexpected link")
    after
      0 -> IO.puts("unlinked")
    end
  end

  defp initialized(mode) do
    receive do {:init_finished, pid, ^mode} -> pid end
  end

  defp assert_no_initializer do
    receive do
      {:init_finished, _, _} -> IO.puts("duplicate initialized")
    after
      0 -> IO.puts("duplicate left initializer untouched")
    end
  end
end
