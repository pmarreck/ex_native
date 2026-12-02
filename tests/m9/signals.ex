defmodule NativeActorSignals do
  def main do
    case System.argv() do
      ["invalid_flag"] -> IO.puts(Process.flag(:trap_exit, :invalid))
      ["unregistered_error"] -> unregistered_error()
      ["missing_link"] -> missing_link()
      [] -> compare_signals()
    end
  end

  defp compare_signals do
    IO.puts(Process.flag(:trap_exit, true))
    IO.puts(Process.flag(:trap_exit, true))

    # Adapted from the two Process.exit/2 cases in Elixir's process_test.exs.
    child = spawn_link(fn -> receive do :end -> :ok end end)
    IO.puts(Process.exit(child, :normal))
    assert_no_exit(child)
    IO.puts(Process.alive?(child))
    IO.puts(Process.exit(child, :abnormal))
    IO.puts(exit_reason(child))
    IO.puts(Process.alive?(child))

    self_exit =
      spawn_link(fn ->
        try do
          Process.exit(self(), :normal)
          exit(:after_self_exit)
        catch
          :exit, _reason -> exit(:caught_self_exit)
        end
      end)

    IO.puts(exit_reason(self_exit))
    IO.puts(Process.alive?(self_exit))

    counterpart = spawn_link(__MODULE__, :wait, [])
    IO.puts(Process.link(counterpart))
    IO.puts(Process.link(counterpart))
    send(counterpart, :kill)
    IO.puts(exit_reason(counterpart))
    assert_no_exit(counterpart)
    IO.puts(Process.link(counterpart))
    IO.puts(exit_reason(counterpart))

    trapped = spawn_link(__MODULE__, :trap_and_wait, [self()])
    receive do :waiting -> :ok end
    IO.puts(Process.exit(trapped, :kill))
    IO.puts(exit_reason(trapped))

    unlinked = spawn_link(__MODULE__, :wait, [])
    unlinked_ref = Process.monitor(unlinked)
    IO.puts(Process.unlink(unlinked))
    send(unlinked, :shutdown)
    receive do {:DOWN, ^unlinked_ref, :process, ^unlinked, reason} -> IO.puts(reason) end
    assert_no_exit(unlinked)

    recipient = self()
    Process.flag(:trap_exit, true)
    IO.puts(Process.exit(recipient, :normal))
    IO.puts(exit_reason(recipient))

    {bridge, bridge_ref} = spawn_monitor(fn -> bridge(recipient) end)
    peer = receive do {:bridge_peer, pid} -> pid end
    send(peer, :failed)
    receive do {:DOWN, ^bridge_ref, :process, ^bridge, reason} -> IO.puts(reason) end
    IO.puts(Process.alive?(bridge))
    IO.puts(Process.alive?(peer))
  end

  def wait do
    receive do reason when is_atom(reason) -> exit(reason) end
  end

  def trap_and_wait(parent) do
    Process.flag(:trap_exit, true)
    send(parent, :waiting)
    receive do {:EXIT, _, :kill} -> exit(:trapped_kill) end
  end

  defp assert_no_exit(pid) do
    receive do
      {:EXIT, ^pid, _reason} -> raise "unexpected exit signal"
    after
      10 -> IO.puts("no exit signal")
    end
  end

  defp bridge(parent) do
    peer = spawn_link(__MODULE__, :wait, [])
    send(parent, {:bridge_peer, peer})
    receive do :end -> :ok end
  end

  defp exit_reason(pid) do
    receive do
      {:EXIT, ^pid, reason} -> reason
    after
      3_000 -> raise "expected an exit signal"
    end
  end

  defp missing_link do
    {pid, ref} = spawn_monitor(fn -> :ok end)
    receive do {:DOWN, ^ref, :process, ^pid, :normal} -> :ok end
    Process.link(pid)
  end

  defp unregistered_error do
    Process.flag(:trap_exit, true)
    child = spawn_link(fn ->
      receive do
        :crash -> Process.flag(:trap_exit, :invalid)
      end
    end)

    reference = Process.monitor(child)
    send(child, :crash)

    reason = receive do
      {:DOWN, ^reference, :process, ^child, reason} -> reason
    end

    IO.puts(reason != :normal)
    IO.puts(exit_reason(child) == reason)
    IO.puts(Process.alive?(child))
  end
end
