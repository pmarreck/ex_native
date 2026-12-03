defmodule NativeProcessInfoContract do
  def main do
    parent = self()
    IO.inspect(:lists.member(parent, :erlang.processes()))
    IO.inspect(:lists.member(:native_process_info_fixture, :erlang.registered()))
    child = spawn(fn ->
      Process.flag(:trap_exit, true)
      send(parent, {:ready, self()})
      receive do :stop -> :ok end
    end)

    first = Process.monitor(child)
    second = Process.monitor(child)
    receive do {:ready, ^child} -> :ok end
    IO.inspect(:lists.member(child, Process.list()))
    IO.inspect(:erlang.process_info(child, :registered_name))
    IO.inspect(Process.info(child, :registered_name))
    IO.inspect(info_matches(child, :registered_name, {:registered_name, []}))
    IO.inspect(Process.info(child, :trap_exit))
    IO.inspect(Process.info(child, :monitored_by) === {:monitored_by, [parent, parent]})
    IO.inspect(Process.demonitor(second))
    IO.inspect(Process.info(child, :monitored_by) === {:monitored_by, [parent]})
    IO.inspect(Process.register(child, :native_process_info_fixture))
    IO.inspect(:lists.member(:native_process_info_fixture, Process.registered()))
    IO.inspect(Process.info(child, :registered_name))
    IO.inspect(Process.link(child))
    IO.inspect(Process.info(child, :links) === {:links, [parent]})
    IO.inspect(Process.unlink(child))
    send(child, :buffered)
    IO.inspect(Process.info(child, :message_queue_len))
    send(child, :stop)
    receive do {:DOWN, ^first, :process, ^child, :normal} -> :ok end
    IO.inspect(:lists.member(child, Process.list()))
    IO.inspect(:lists.member(:native_process_info_fixture, :erlang.registered()))
    IO.inspect(Process.info(child, :registered_name))
    IO.inspect(:erlang.process_info(child, :trap_exit))
    IO.inspect(invalid_pid())
    IO.inspect(invalid_item())
  end

  defp info_matches(pid, item, expected) do
    Process.info(pid, item) === expected
  end

  def aliases do
    main()
    parent = self()
    child = spawn(fn ->
      reply_alias = Process.alias([:reply])
      send(parent, {:alias, self(), reply_alias})
      receive do :stop -> :ok end
    end)
    watched = Process.monitor(child)
    receive do
      {:alias, ^child, destination} ->
        send(destination, :first)
        send(destination, :second)
        IO.inspect(Process.info(child, :message_queue_len))
    end
    send(child, :stop)
    receive do {:DOWN, ^watched, :process, ^child, :normal} -> :ok end
  end

  defp invalid_pid do
    _ = :erlang.process_info(:not_a_pid, :registered_name)
    :unexpected_success
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_item do
    _ = :erlang.process_info(self(), 1)
    :unexpected_success
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
