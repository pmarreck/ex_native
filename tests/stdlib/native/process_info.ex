defmodule NativeProcessInfoContract do
  # Native counters count source invocations, live frames and occupied
  # mailbox slots. The VM measures different units, so check these separately.
  def accounting do
    pid = self()
    {:reductions, before_count} = Process.info(pid, :reductions)
    {:stack_size, baseline} = Process.info(pid, :stack_size)
    {frames, count} = recur(pid, 24)
    {:stack_size, after_call} = Process.info(pid, :stack_size)
    IO.inspect({count >= before_count + 25, frames > baseline, after_call == baseline})
    {:heap_size, initial} = Process.info(pid, :heap_size)
    send(pid, :one)
    {:heap_size, queued} = Process.info(pid, :heap_size)
    receive do :one -> :ok end
    {:heap_size, final} = Process.info(pid, :heap_size)
    IO.inspect({queued > initial, initial == final})
  end

  defp recur(pid, 0) do
    {:stack_size, frames} = Process.info(pid, :stack_size)
    {:reductions, count} = Process.info(pid, :reductions)
    {frames, count}
  end
  defp recur(pid, n), do: recur(pid, n - 1)

  @fields [:current_function, :initial_call, :status, :message_queue_len, :links,
           :dictionary, :trap_exit, :error_handler, :priority, :group_leader,
           :total_heap_size, :heap_size, :stack_size, :reductions, :garbage_collection,
           :suspending]
  defp live(info) when is_list(info), do: info
  defp default_fields do
    parent = self()
    {pid, ref} = spawn_monitor(fn ->
      Process.put(:test, :ok)
      send(parent, :ready)
      receive do :stop -> :ok end
    end)
    receive do :ready -> :ok end
    values = live(Process.info(pid))
    IO.inspect(Keyword.keys(values) == @fields)
    IO.inspect(Keyword.get(values, :trap_exit) == false)
    IO.inspect(Keyword.get(values, :dictionary) == [test: :ok])
    IO.inspect(Keyword.get(values, :group_leader) == Process.group_leader())
    IO.inspect(Keyword.get(values, :priority) == :normal)
    IO.inspect(Keyword.get(values, :error_handler) == :error_handler)
    IO.inspect(Keyword.get(values, :suspending) == [])
    Process.register(pid, :default_info_target)
    named = live(:erlang.process_info(pid))
    IO.inspect(Keyword.keys(named) == [:registered_name | @fields])
    IO.inspect(Keyword.get(named, :registered_name) == :default_info_target)
    send(pid, :queued)
    IO.inspect(Keyword.get(Process.info(pid), :message_queue_len, :missing) == 1)
    send(pid, :stop)
    receive do {:DOWN, ^ref, :process, ^pid, :normal} -> :ok end
    IO.inspect(Process.info(pid))
    IO.inspect(:erlang.process_info(pid))
    IO.inspect(Keyword.get(Process.info(self()), :current_function))
    IO.inspect(read_priority(Process.info(pid)))
    IO.inspect(read_priority(Process.info(self())))
    IO.inspect(invalid_default_pid())
  end

  defp read_priority(info) do
    Keyword.get(info, :priority)
  rescue
    FunctionClauseError -> :not_alive
  end

  defp invalid_default_pid do
    Process.info(:invalid)
  rescue
    e in ArgumentError -> Exception.message(e)
  end

  defp resource_fields do
    pid = self()
    [heap_size: heap, total_heap_size: total, stack_size: stack, reductions: count,
     heap_size: again, reductions: same] = Process.info(pid, [:heap_size, :total_heap_size, :stack_size,
       :reductions, :heap_size, :reductions])
    IO.inspect({heap > 0, total >= heap, stack > 0, count >= 0, heap == again, count == same})
    {:garbage_collection, options} = Process.info(pid, :garbage_collection)
    IO.inspect(Keyword.keys(options) == [:max_heap_size, :min_bin_vheap_size, :min_heap_size, :fullsweep_after, :minor_gcs])
    {:priority, priority} = Process.info(pid, :priority)
    {:suspending, suspended} = Process.info(pid, :suspending)
    {:error_handler, handler} = Process.info(pid, :error_handler)
    IO.inspect({priority, suspended, handler})
    IO.inspect(observe_activity(pid, count))
  end

  defp observe_activity(pid, before_count) do
    {:reductions, after_count} = Process.info(pid, :reductions)
    after_count > before_count
  end

  defp spawn_argument_error(args) do
    {pid, ref} = spawn_monitor(__MODULE__, :wait_for_release, args)
    send(pid, :release)
    receive do {:DOWN, ^ref, :process, ^pid, _} -> :unexpected_child end
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp named(arguments) do
    spawn_monitor(__MODULE__, :wait_for_release, arguments)
  end

  defp raw, do: :erlang.process_info(self(), :current_function)

  def wait_for_release(parent) do
    send(parent, :inside)
    receive do :release -> :ok end
  end

  defp locations do
    IO.inspect(spawn_argument_error(:bad))
    IO.inspect(spawn_argument_error([self() | :bad]))
    IO.inspect(raw())
    IO.inspect(:erlang.process_info(self(), [:current_function, :status, :current_function]))
    IO.inspect(Process.info(self(), :current_function))
    {worker, watch} = named([self()])
    receive do :inside -> :ok end
    IO.inspect(Process.info(worker, :initial_call))
    send(worker, :release)
    receive do {:DOWN, ^watch, :process, ^worker, :normal} -> :ok end
    IO.inspect(Process.info(self(), [:status, :current_function]))
    parent = self()
    {child, ref} = spawn_monitor(__MODULE__, :wait_for_release, [parent])
    receive do :inside -> :ok end
    IO.inspect(:erlang.process_info(child, [:initial_call, :current_function]))
    IO.inspect(Process.info(child, :current_function))
    IO.inspect(Process.info(child, :initial_call))
    send(child, :release)
    receive do {:DOWN, ^ref, :process, ^child, :normal} -> :ok end
    IO.inspect(Process.info(child, :current_function))
    IO.inspect(Process.info(child, :initial_call))
  end

  defp observed_calls do
    me = self()
    0 = Process.flag(me, :save_calls, 24)
    true = Process.alive?(me)
    nil = Process.whereis(:history_target)
    true = Process.register(me, :history_target)
    ^me = Process.whereis(:history_target)
    true = Process.unregister(:history_target)
    false = Process.flag(:trap_exit, false)
    receive do :unlikely -> :unexpected after 0 -> :timeout end
    receive do after 0 -> :timeout end
    events = Process.info(me, :last_calls)
    24 = Process.flag(me, :save_calls, 0)
    IO.inspect(events)
  end

  defp saved_events do
    parent = self()
    {worker, monitor} = spawn_monitor(fn ->
      send(parent, :recording_ready)
      receive do :first -> send(parent, :seen) end
      receive do :finish -> :ok end
    end)
    receive do :recording_ready -> :ok end
    IO.inspect(Process.info(worker, :last_calls))
    0 = Process.flag(worker, :save_calls, 3)
    send(worker, :first)
    receive do :seen -> :ok end
    IO.inspect(Process.info(worker, :last_calls))
    IO.inspect(:erlang.process_info(worker, [:last_calls, :last_calls]))
    3 = Process.flag(worker, :save_calls, 1)
    IO.inspect(Process.info(worker, :last_calls))
    1 = Process.flag(worker, :save_calls, 0)
    IO.inspect(Process.info(worker, :last_calls))
    send(worker, :finish)
    receive do {:DOWN, ^monitor, :process, ^worker, :normal} -> :ok end
    IO.inspect(Process.info(worker, :last_calls))
    0 = :erlang.process_flag(self(), :save_calls, 3)
    calls = :erlang.process_info(self(), :last_calls)
    3 = :erlang.process_flag(self(), :save_calls, 0)
    IO.inspect(calls)
  end

  defp flags do
    {worker, ref} = spawn_monitor(fn ->
      receive do :stop -> :ok end
    end)
    IO.inspect(Process.flag(self(), :save_calls, 0))
    IO.inspect(Process.flag(worker, :save_calls, 4))
    IO.inspect(Process.flag(worker, :save_calls, 10_000))
    flag_error(worker, :save_calls, -1)
    flag_error(worker, :save_calls, 10_001)
    flag_error(worker, :save_calls, :invalid)
    flag_error(worker, :trap_exit, true)
    flag_error(:not_a_pid, :save_calls, 1)
    IO.inspect(:erlang.process_flag(worker, :save_calls, 0))
    send(worker, :stop)
    receive do {:DOWN, ^ref, :process, ^worker, :normal} -> :ok end
    flag_error(worker, :save_calls, 1)
    flag_error(worker, :trap_exit, true)
  end

  defp flag_error(worker, flag, limit) do
    IO.inspect(Process.flag(worker, flag, limit))
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  def main do
    default_fields()
    resource_fields()
    flags()
    locations()
    IO.inspect(Process.info(self(), :status))
    IO.inspect(:erlang.process_info(self(), [:status, :trap_exit, :status]))
    saved_events()
    observed_calls()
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
    IO.inspect(Process.info(child, :status) == nil)
    IO.inspect(:erlang.process_info(child, :registered_name))
    IO.inspect(Process.info(child, :registered_name))
    IO.inspect(info_matches(child, :registered_name, {:registered_name, []}))
    IO.inspect(Process.info(child, :trap_exit))
    IO.inspect(Process.info(child, :initial_call))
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
    IO.inspect(Process.info(child, :status) == nil)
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
    {:dictionary, pairs} = Process.info(child, :dictionary)
    IO.inspect(:lists.member({:native_info_key, {:stored, 1}}, pairs))
    IO.inspect(:erlang.process_info(child, [:dictionary, :dictionary]) === [dictionary: pairs, dictionary: pairs])
    IO.inspect(:lists.member({:native_info_key, {:stored, 1}}, Process.get()))
    IO.inspect(:erlang.process_info(child, {:dictionary, :native_info_key}))
    IO.inspect(:erlang.process_info(child, {:dictionary, :native_missing_key}))
    IO.inspect(Process.get_label(child))
    IO.inspect(Process.info(child, :dictionary) == nil)
    IO.inspect(Process.get_label(self()))
    watched = Process.monitor(child)
    send(child, :stop)
    receive do {:DOWN, ^watched, :process, ^child, :normal} -> :ok end
    IO.inspect(:erlang.process_info(child, {:dictionary, :native_info_key}))
    IO.inspect(Process.get_label(child))
    IO.inspect(Process.info(child, :dictionary) == nil)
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
