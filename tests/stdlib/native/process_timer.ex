defmodule NativeProcessTimerContract do
  defp pending_delay, do: 900_000

  def deliver(parent, tag), do: send(parent, tag)
  defp schedule(owner, operation, inputs), do: :timer.apply_after(5, owner, operation, inputs)

  def main do
    immediate()
    pending_and_canceled()
    destination_exit()
    named_destination()
    asynchronous()
    reference_subtypes()
    IO.inspect(invalid_delay(-1))
    IO.inspect(invalid_delay(-100_000_000_000_000_000_000_000_000_000_000))
    IO.inspect(invalid_delay(100_000_000_000_000_000_000_000_000_000_000))
    IO.inspect(invalid_destination())
    IO.inspect(invalid_creation_options())
    IO.inspect(invalid_read_reference())
    IO.inspect(invalid_read_options())
    IO.inspect(invalid_cancel_options())
    timer_module()
  end

  # ExNative's own :timer, compared with OTP's: each part waits for its own
  # messages, so leftover interval ticks cannot change what is printed.
  defp timer_module do
    parent = self()
    IO.inspect(elem(:timer.send_after(0, :instant), 0))
    receive do :instant -> IO.inspect(:instant) end
    {:ok, sent} = :timer.send_after(5, parent, :delayed)
    receive do :delayed -> IO.inspect(:delayed) end
    IO.inspect(:timer.cancel(sent))
    {:ok, pending} = :timer.send_after(pending_delay(), :never)
    IO.inspect(:timer.cancel(pending))
    IO.inspect(:timer.cancel(:not_a_timer))
    {:ok, ticking} = :timer.send_interval(5, :tick)
    receive do :tick -> :ok end
    receive do :tick -> IO.inspect(:ticked_twice) end
    IO.inspect(:timer.cancel(ticking))
    {:ok, to_parent} = :timer.send_interval(5, parent, :tock)
    receive do :tock -> IO.inspect(:tocked) end
    IO.inspect(:timer.cancel(to_parent))
    {:ok, _} = :timer.apply_after(5, fn -> send(parent, :applied) end)
    receive do :applied -> IO.inspect(:applied) end
    {:ok, _} = :timer.apply_after(5, fn tag -> send(parent, tag) end, [:applied_with])
    receive do :applied_with -> IO.inspect(:applied_with) end
    {:ok, repeating} = :timer.apply_interval(5, fn -> send(parent, :interval_applied) end)
    receive do :interval_applied -> IO.inspect(:interval_applied) end
    IO.inspect(:timer.cancel(repeating))
    {:ok, sequential} = :timer.apply_repeatedly(5, fn -> send(parent, :repeated) end)
    receive do :repeated -> IO.inspect(:repeated) end
    IO.inspect(:timer.cancel(sequential))
    {:ok, _} = schedule(__MODULE__, :deliver, [parent, :delayed_mfa])
    receive do :delayed_mfa -> IO.inspect(:delayed_mfa) end
    {:ok, periodic} = :timer.apply_interval(5, __MODULE__, :deliver, [parent, :interval_mfa])
    receive do :interval_mfa -> IO.inspect(:interval_mfa) end
    IO.inspect(:timer.cancel(periodic))
    {:ok, serial} = :timer.apply_repeatedly(5, __MODULE__, :deliver, [parent, :serial_mfa])
    receive do :serial_mfa -> IO.inspect(:serial_mfa) end
    IO.inspect(:timer.cancel(serial))
    IO.inspect(ended_by(fn pid -> :timer.exit_after(5, pid, :bye) end))
    IO.inspect(ended_by(fn pid -> :timer.kill_after(5, pid) end))
    IO.inspect(ended_by_itself(fn -> :timer.exit_after(5, :own_reason) end))
    IO.inspect(ended_by_itself(fn -> :timer.kill_after(5) end))
  end

  defp ended_by(start) do
    pid = spawn(fn -> receive do :never -> :ok end end)
    ref = Process.monitor(pid)
    {:ok, _} = start.(pid)
    receive do {:DOWN, ^ref, :process, ^pid, reason} -> exit_reason(reason) end
  end

  defp ended_by_itself(start) do
    {pid, ref} = spawn_monitor(fn ->
      {:ok, _} = start.()
      receive do :never -> :ok end
    end)
    receive do {:DOWN, ^ref, :process, ^pid, reason} -> exit_reason(reason) end
  end

  defp exit_reason(reason) when is_atom(reason), do: reason
  defp exit_reason(_reason), do: :other

  defp immediate do
    timer = :erlang.start_timer(0, self(), :relative)
    receive do
      {:timeout, ^timer, :relative} -> IO.inspect(Process.read_timer(timer))
    end

    timer = :erlang.send_after(0, self(), :sent)
    receive do
      :sent -> IO.inspect(Process.read_timer(timer))
    end

    absolute = :erlang.monotonic_time(:millisecond) - 1
    timer = Process.send_after(self(), :absolute, absolute, abs: true)
    receive do
      :absolute -> IO.inspect(Process.cancel_timer(timer))
    end
  end

  defp pending_and_canceled do
    timer = Process.send_after(self(), :canceled, pending_delay())
    IO.inspect({remaining?(Process.read_timer(timer)), remaining?(Process.cancel_timer(timer))})
    IO.inspect({Process.read_timer(timer), Process.cancel_timer(timer)})

    timer = Process.send_after(self(), :canceled, pending_delay())
    IO.inspect({Process.cancel_timer(timer, info: false), Process.read_timer(timer)})
  end

  defp destination_exit do
    child = spawn(fn -> receive do :stop -> :ok end end)
    watch = Process.monitor(child)
    timer = Process.send_after(child, :canceled_with_process, pending_delay())
    IO.inspect(remaining?(Process.read_timer(timer)))
    send(child, :stop)

    receive do
      {:DOWN, ^watch, :process, ^child, :normal} -> :ok
    end

    IO.inspect({Process.read_timer(timer), Process.cancel_timer(timer)})
    dead_timer = :erlang.start_timer(pending_delay(), child, :dead_process)
    IO.inspect({is_reference(dead_timer), Process.read_timer(dead_timer)})
  end

  defp named_destination do
    name = :exnative_timer_test_recipient
    timer = Process.send_after(name, :unregistered, pending_delay())
    IO.inspect(remaining?(Process.read_timer(timer)))
    Process.register(self(), name)
    IO.inspect(remaining?(Process.cancel_timer(timer)))
    timer = :erlang.start_timer(0, name, :named_process, abs: false)
    receive do
      {:timeout, ^timer, :named_process} -> IO.inspect(:named_process)
    end
    Process.unregister(name)
  end

  defp asynchronous do
    timer = :erlang.start_timer(pending_delay(), self(), :asynchronous)
    IO.inspect(:erlang.read_timer(timer, async: true))
    IO.inspect(Process.cancel_timer(timer, async: true))

    receive do
      {:read_timer, ^timer, time} -> IO.inspect(remaining?(time))
    end
    receive do
      {:cancel_timer, ^timer, time} -> IO.inspect(remaining?(time))
    end

    timer = Process.send_after(self(), :canceled, pending_delay())
    IO.inspect(Process.cancel_timer(timer, async: true, info: false))
    IO.inspect(Process.read_timer(timer))
  end

  defp remaining?(value) when is_integer(value), do: value >= 0
  defp remaining?(_), do: false

  defp reference_subtypes do
    {_, reference} = :binary.compile_pattern("separator")
    IO.inspect({is_reference(reference), send(reference, :unrouted), Process.unalias(reference)})
    IO.inspect(Process.send(reference, :unrouted, [:noconnect]))
    send(self(), :after_reference_sends)
    receive do
      :unrouted -> IO.inspect(:unexpected_delivery)
      :after_reference_sends -> IO.inspect(:reference_sends_dropped)
    end

    IO.inspect({Process.read_timer(reference), Process.cancel_timer(reference)})
    IO.inspect({Process.demonitor(reference), Process.demonitor(reference, [:info])})

    send(self(), {:probe, reference, :process, self(), :normal})
    IO.inspect(Process.demonitor(reference, [:flush, :info]))
    IO.inspect(:erlang.read_timer(reference, async: true))
    receive do
      {:probe, ^reference, :process, _, _} -> IO.inspect(:probe_leaked)
      {:read_timer, ^reference, false} -> IO.inspect(:reference_acknowledged)
    end
  end

  defp invalid_delay(delay) do
    _ = :erlang.send_after(delay, self(), :invalid_delay)
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_destination do
    _ = :erlang.send_after(0, make_ref(), :reference)
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_creation_options do
    _ = :erlang.send_after(0, self(), :invalid, abs: :invalid)
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_read_reference do
    _ = :erlang.read_timer(:invalid, [])
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_read_options do
    _ = :erlang.read_timer(make_ref(), info: false)
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_cancel_options do
    _ = :erlang.cancel_timer(make_ref(), async: :invalid)
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
