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
    IO.inspect(:erlang.process_info(child, []))
    IO.inspect(:erlang.process_info(child, [:registered_name, :trap_exit, :registered_name]))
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
    IO.inspect(info_matches(child, [:links, :monitored_by], [links: [parent], monitored_by: [parent]]))
    IO.inspect(Process.unlink(child))
    send(child, :buffered)
    IO.inspect(Process.info(child, :message_queue_len))
    IO.inspect(Process.info(child, [:message_queue_len, :trap_exit, :message_queue_len]))
    send(child, :stop)
    receive do {:DOWN, ^first, :process, ^child, :normal} -> :ok end
    IO.inspect(:lists.member(child, Process.list()))
    IO.inspect(:lists.member(:native_process_info_fixture, :erlang.registered()))
    IO.inspect(Process.info(child, :registered_name))
    IO.inspect(:erlang.process_info(child, :trap_exit))
    IO.inspect(:erlang.process_info(child, []))
    IO.inspect(Process.info(child, []))
    IO.inspect(invalid_pid())
    IO.inspect(invalid_item())
    IO.inspect(invalid_spec(:does_not_exist))
    IO.inspect(invalid_spec([:does_not_exist]))
    IO.inspect(invalid_spec([:trap_exit, 1]))
    IO.inspect(invalid_spec([:trap_exit | 1]))
    dictionary()
    raw_names()
  end

  # Another process's dictionary entry, {:dictionary, key}, and the label
  # Process.get_label/1 reads from it: present, never stored, and after the
  # process has exited.
  defp dictionary do
    parent = self()
    child = spawn(fn ->
      Process.put(:native_info_key, {:stored, 1})
      Process.set_label({:native_label, 2})
      send(parent, :stored)
      receive do :stop -> :ok end
    end)
    receive do :stored -> :ok end
    IO.inspect(:erlang.process_info(child, {:dictionary, :native_info_key}))
    IO.inspect(:erlang.process_info(child, {:dictionary, :native_missing_key}))
    IO.inspect(Process.get_label(child))
    IO.inspect(Process.get_label(self()))
    watched = Process.monitor(child)
    send(child, :stop)
    receive do {:DOWN, ^watched, :process, ^child, :normal} -> :ok end
    IO.inspect(:erlang.process_info(child, {:dictionary, :native_info_key}))
    IO.inspect(Process.get_label(child))
  end

  defp info_matches(pid, item, expected) do
    Process.info(pid, item) === expected
  end

  defp raw_names do
    parent = self()
    child = spawn(fn -> receive do :stop -> :ok end end)
    watched = Process.monitor(child)
    IO.inspect(:erlang.register(raw_name(:native_raw_owner), raw_pid(parent)))
    IO.inspect(:erlang.register(:true, child))
    IO.inspect(:erlang.whereis(:true) === child)
    IO.inspect(Process.whereis(:true) === child)
    IO.inspect(invalid_register(:undefined, child))
    IO.inspect(invalid_register(1, :not_pid))
    IO.inspect(invalid_register(:undefined, :not_pid))
    IO.inspect(invalid_register(:other, :not_pid))
    IO.inspect(invalid_register(:native_raw_owner, child))
    IO.inspect(:erlang.unregister(:true))
    IO.inspect(invalid_register(:native_raw_owner, child))
    IO.inspect(invalid_whereis(1))
    IO.inspect(invalid_unregister(:true))
    IO.inspect(invalid_unregister(1))
    IO.inspect(:erlang.register(:false, child))
    send(child, :stop)
    receive do {:DOWN, ^watched, :process, ^child, :normal} -> :ok end
    IO.inspect(invalid_register(:native_raw_owner, child))
    IO.inspect(:erlang.whereis(:false) === :undefined)
    IO.inspect(Process.whereis(:false) === nil)
    IO.inspect(:erlang.unregister(:native_raw_owner))
  end

  defp raw_name(name) do
    IO.puts("registration name")
    name
  end

  defp raw_pid(pid) do
    IO.puts("registration pid")
    pid
  end

  defp invalid_register(name, pid) do
    :erlang.register(name, pid)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_whereis(name) do
    :erlang.whereis(name)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_unregister(name) do
    :erlang.unregister(name)
  rescue
    error in ArgumentError -> Exception.message(error)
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
        IO.inspect(Process.info(child, [:message_queue_len, :message_queue_len]))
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

  defp invalid_spec(item) do
    _ = :erlang.process_info(self(), item)
    :unexpected_success
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
