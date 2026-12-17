defmodule NativeHibernateContract do
  def main do
    parent = self()
    {child, monitor} = spawn_monitor(fn ->
      Process.put(:before, 42)
      send(self(), :first)
      try do
        Process.hibernate(__MODULE__, :resume, [parent, announce(parent)])
        send(parent, :returned)
      after
        send(parent, :old_after)
      end
    end)
    receive do {:prepared, ^child} -> IO.puts("prepared") end
    receive do {:ready, ^child, first, value} -> IO.inspect({first, value}) end
    send(child, :second)
    receive do {:awake, ^child, second} -> IO.inspect(second) end
    receive do {:DOWN, ^monitor, :process, ^child, reason} -> IO.inspect(reason) end
    receive do
      unexpected -> IO.inspect(unexpected)
    after
      0 -> IO.puts("empty")
    end
  end

  defp announce(parent) do
    send(parent, {:prepared, self()})
    self()
  end

  def resume(parent, expected) do
    true = self() == expected
    receive do
      :first -> send(parent, {:ready, self(), :first, Process.get(:before)})
    end
    hibernate_again([parent])
  end

  defp hibernate_again(arguments) do
    :erlang.hibernate(__MODULE__, :finish, arguments)
  end

  def finish(parent) do
    receive do
      :second -> send(parent, {:awake, self(), :second})
    end
  end
end

defmodule NativeWakeTarget do
  def resume(previous, label) do
    receive do
      :wake -> IO.inspect({label, self() === previous})
    end
  end
end

defmodule NativeRootHibernate do
  def main do
    send(self(), :wake)
    Process.hibernate(NativeWakeTarget, :resume, [self(), NativeWakeTarget])
    IO.puts("unexpected return")
  end

  # Keep the CLI process alive to observe the hibernating process's exit.
  def observe do
    {pid, ref} = spawn_monitor(&main/0)
    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} -> :ok
      {:DOWN, ^ref, :process, ^pid, reason} -> exit(reason)
    end
  end
end
