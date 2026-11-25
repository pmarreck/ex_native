defmodule NativeActorMonitors do
  def main do
    parent = self()
    child = spawn(fn -> receive do :go -> :ok end end)
    reference = Process.monitor(child)
    send(child, :go)
    IO.puts(down(reference, child))
    IO.puts(Process.alive?(child))

    late = Process.monitor(child)
    IO.puts(down(late, child))

    explicit = spawn(fn -> receive do :go -> exit(:finished) end end)
    explicit_ref = :erlang.monitor(:process, explicit)
    send(explicit, :go)
    IO.puts(down(explicit_ref, explicit))

    waiting = spawn(fn -> receive do :go -> send(parent, :worker_finished) end end)
    canceled = Process.monitor(waiting)
    retained = Process.monitor(waiting)
    IO.puts(Process.demonitor(canceled, [:info]))
    IO.puts(Process.demonitor(canceled, [:info]))
    IO.puts(Process.demonitor(canceled))
    send(waiting, :go)
    receive do :worker_finished -> :ok end
    IO.puts(down(retained, waiting))

    receive do
      {:DOWN, ^canceled, _, _, _} -> raise "canceled monitor notified"
    after
      0 -> :ok
    end

    flush = make_ref()
    send(parent, {:first, flush, :tag, parent, :value})
    send(parent, {:second, flush, :tag, parent, :value})
    send(parent, :untouched)
    IO.puts(Process.demonitor(flush, [:flush, :info]))

    receive do
      {:first, ^flush, _, _, _} -> IO.puts("unflushed tuple")
      {:second, ^flush, _, _, _} -> IO.puts("retained second tuple")
    after
      0 -> IO.puts("missing tuple")
    end

    receive do :untouched -> IO.puts("retained unrelated message") end

    {spawned, spawned_ref} = spawn_monitor(fn -> :ok end)
    IO.puts(down(spawned_ref, spawned))

    {requested, requested_ref} = spawn_monitor(__MODULE__, :exit_worker, [:requested])
    IO.puts(down(requested_ref, requested))
  end

  def exit_worker(reason), do: exit(reason)

  defp down(reference, pid) do
    receive do
      {:DOWN, ^reference, :process, ^pid, reason} -> reason
    after
      3_000 -> raise "monitor did not notify"
    end
  end
end
