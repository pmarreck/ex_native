defmodule NativeProcessMonitorContract do
  def main do
    reply_before_down()
    down_then_alias(:demonitor)
    down_then_alias(:explicit_unalias)
    explicit_demonitor(:reply_demonitor)
    explicit_demonitor(:explicit_unalias)
    explicit_unalias()
    tagged_priority()
    registered_subject()
    IO.inspect(invalid([:bad_option]))
    IO.inspect(invalid([alias: :bad_mode]))
    IO.inspect(invalid([:priority | :improper]))
  end

  defp reply_before_down do
    subject =
      spawn(fn ->
        receive do
          {:request, reference} ->
            send(reference, :reply)
            send(reference, :duplicate)
        end
      end)

    request = Process.monitor(subject, alias: :reply_demonitor)
    witness = Process.monitor(subject)
    send(subject, {:request, request})

    receive do
      :reply -> IO.inspect(:reply)
    end

    # The additional monitor establishes that the subject has terminated.
    receive do
      {:DOWN, ^witness, :process, ^subject, :normal} -> :ok
    end

    IO.inspect(Process.demonitor(request, [:info]))
    IO.inspect(Process.unalias(request))
    send(self(), :barrier)

    receive do
      {:DOWN, ^request, :process, ^subject, _} -> IO.inspect(:leaked_down)
      :duplicate -> IO.inspect(:duplicate_reply)
      :barrier -> IO.inspect(:reply_demonitored)
    end
  end

  defp down_then_alias(mode) do
    subject = idle()
    reference = :erlang.monitor(:process, subject, alias: mode)
    send(subject, :stop)

    receive do
      {:DOWN, ^reference, :process, ^subject, :normal} -> :ok
    end

    IO.inspect({mode, alias_delivers?(reference), Process.unalias(reference)})
  end

  defp explicit_demonitor(mode) do
    subject = idle()
    reference = Process.monitor(subject, alias: mode)
    witness = Process.monitor(subject)
    IO.inspect({mode, Process.demonitor(reference, [:info]), alias_delivers?(reference)})
    IO.inspect(Process.unalias(reference))
    send(subject, :stop)

    receive do
      {:DOWN, ^witness, :process, ^subject, :normal} -> :ok
    end

    send(self(), :barrier)

    receive do
      {:DOWN, ^reference, :process, ^subject, _} -> IO.inspect(:leaked_down)
      :barrier -> IO.inspect(:demonitored_explicitly)
    end
  end

  defp explicit_unalias do
    subject = idle()
    reference = Process.monitor(subject, alias: :reply_demonitor)
    IO.inspect(Process.unalias(reference))
    send(subject, :stop)

    receive do
      {:DOWN, ^reference, :process, ^subject, :normal} -> IO.inspect(:still_monitored)
    end

    dead_reference = Process.monitor(subject, alias: :demonitor)
    receive do
      {:DOWN, ^dead_reference, :process, ^subject, :noproc} -> IO.inspect(:noproc)
    end
    IO.inspect(alias_delivers?(dead_reference))
  end

  defp tagged_priority do
    parent = self()
    tag = {:tagged, make_ref()}

    subject =
      spawn(fn ->
        receive do
          :stop -> send(parent, :ordinary)
        end
      end)

    priority = :erlang.monitor(:process, subject, [:priority, {:tag, :replaced}, {:tag, tag}])
    witness = Process.monitor(subject)
    send(subject, :stop)

    receive do
      {:DOWN, ^witness, :process, ^subject, :normal} -> :ok
    end

    receive do
      {^tag, ^priority, :process, ^subject, :normal} -> IO.inspect(:priority_down)
    end

    receive do
      :ordinary -> IO.inspect(:ordinary)
    end
  end

  defp idle do
    spawn(fn ->
      receive do
        :stop -> :ok
      end
    end)
  end

  defp registered_subject do
    name = :exnative_registered_monitor_subject
    missing = Process.monitor(name)

    receive do
      {:DOWN, ^missing, :process, {^name, node}, :noproc} -> IO.inspect(node)
    end

    child = idle()
    Process.register(child, name)
    watch = Process.monitor(name, alias: :demonitor, tag: :named_down)
    Process.unregister(name)
    Process.register(self(), name)
    send(child, :stop)

    receive do
      {:named_down, ^watch, :process, {^name, node}, :normal} -> IO.inspect(node)
    end

    IO.inspect(alias_delivers?(watch))
    Process.unregister(name)
  end

  defp alias_delivers?(reference) do
    send(reference, :probe_alias)
    send(self(), :barrier)
    receive do
      :probe_alias ->
        receive do :barrier -> true end
      :barrier ->
        false
    end
  end

  defp invalid(options) do
    _ = Process.monitor(self(), options)
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
