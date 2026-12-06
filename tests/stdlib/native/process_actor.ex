# The Process functions that need other processes, built for the actor
# target from ExNative's own Process and compared with BEAM's output (flake
# check stdlibNative). Every result is deterministic: the other process
# waits for a message that never comes until it is killed.
defmodule NativeStdlibProcessActor do
  def main do
    IO.inspect(Process.alive?(self()))
    IO.inspect(Process.flag(:trap_exit, true))
    IO.inspect(Process.register(self(), :native_stdlib_main))
    # Native code cannot inspect a pid yet, so lookups are compared.
    IO.inspect(Process.whereis(:native_stdlib_main) == self())
    IO.inspect(Process.unregister(:native_stdlib_main))
    IO.inspect(Process.whereis(:native_stdlib_main) == nil)
    pid = spawn(fn -> receive do :stop -> :ok end end)
    IO.inspect(Process.demonitor(Process.monitor(pid)))
    IO.inspect(Process.demonitor(Process.monitor(pid), [:flush]))
    IO.inspect(Process.link(pid))
    IO.inspect(Process.unlink(pid))
    ref = Process.monitor(pid)
    IO.inspect(Process.exit(pid, :kill))

    receive do
      {:DOWN, ^ref, :process, ^pid, reason} -> IO.inspect(reason)
    end

    IO.inspect(Process.alive?(pid))
    pid_order()
  end

  # Local pids order by creation, as BEAM numbers them.
  defp pid_order do
    first = spawn(fn -> :ok end)
    second = spawn(fn -> :ok end)
    IO.inspect({self() < first, first < second, second > first, first <= first, first >= second})
    IO.inspect(Enum.sort([second, self(), first]) == [self(), first, second])
    IO.inspect({first < :atom, first > {}, first < %{}, {first, 1} < {second, 0}})
  end
end
