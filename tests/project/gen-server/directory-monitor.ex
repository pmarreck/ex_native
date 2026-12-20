defmodule ForwardDirectory do
  def whereis_name(key), do: :global.whereis_name(key)
  def register_name(key, pid), do: :global.register_name(key, pid)
  def unregister_name(key), do: :global.unregister_name(key)
end

defmodule SecondDirectory do
  def whereis_name(key), do: :global.whereis_name({:second, key})
  def register_name(key, pid), do: :global.register_name({:second, key}, pid)
  def unregister_name(key), do: :global.unregister_name({:second, key})
end

defmodule MonitorClient do
  use GenServer

  def init(:skip), do: :ignore
  def init(:bad), do: {:error, :refused}
  def init(n), do: {:ok, n}
  def handle_call(:get, _, n), do: {:reply, n, n}

  defp start(name, value), do: :gen_server.start_monitor(name, __MODULE__, value, [])

  defp watch(first, value) do
    directory = if first, do: ForwardDirectory, else: SecondDirectory
    name = {:via, directory, :counter}
    {:ok, {pid, ref}} = start(name, value)
    {:error, {:already_started, ^pid}} = start(name, 0)
    IO.inspect({is_reference(ref), :gen_server.call(name, :get)})
    :ok = :gen_server.stop(name)
    IO.inspect(start(name, :skip))
    IO.inspect(start(name, :bad))
    IO.inspect(GenServer.whereis(name))
    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} -> IO.puts("normal")
    end
    receive do
      {:DOWN, _, :process, _, _} -> IO.puts("unexpected monitor")
    after
      0 -> IO.puts("clean")
    end
  end

  def run do
    watch(true, 41)
    watch(false, 42)
  end
end
