defmodule NativeProcessTimerContract do
  defp pending_delay, do: 900_000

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
  end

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
