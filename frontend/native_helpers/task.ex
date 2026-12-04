Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Task do
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  @moduledoc false

  def child_spec(argument) do
    %{id: Task, start: {Task, :start_link, [argument]}, restart: :temporary}
  end

  def start(operation) when is_function(operation, 0) do
    {:ok, spawn(start_operation(operation))}
  end

  def start(module, function, args) when is_atom(module) and is_atom(function) and is_list(args) do
    {:ok, spawn(start_named_operation(module, function, args))}
  end

  def start_link(operation) when is_function(operation, 0) do
    {:ok, spawn_link(start_operation(operation))}
  end

  def start_link(module, function, args) when is_atom(module) and is_atom(function) and is_list(args) do
    {:ok, spawn_link(start_named_operation(module, function, args))}
  end

  defp start_operation(operation) do
    {ancestors, callers} = task_context()
    initial_call = :erlang.fun_info_mfa(operation)

    fn ->
      Process.put(:"$initial_call", initial_call)
      put_task_paths(ancestors, callers)
      operation.()
    end
  end

  defp start_named_operation(module, function, args) do
    {ancestors, callers} = task_context()

    fn ->
      Process.put(:"$initial_call", {module, function, length(args)})
      put_task_paths(ancestors, callers)
      :erlang.apply(module, function, args)
    end
  end

  defp task_context do
    parent = self()
    ancestors = task_path(parent, :erlang.get(:"$ancestors"))
    callers = task_path(parent, :erlang.get(:"$callers"))
    {ancestors, callers}
  end

  defp put_task_paths(ancestors, callers) do
    Process.put(:"$ancestors", ancestors)
    Process.put(:"$callers", callers)
  end

  defp task_path(parent, path) when is_list(path), do: [parent | path]
  defp task_path(parent, _path), do: [parent]

  def async(operation) when is_function(operation, 0) do
    owner = self()
    worker =
      spawn_link(fn ->
        receive do
          {:exnative_task_start, ^owner, reference} when is_reference(reference) ->
            reply = operation.()
            send(reference, {reference, reply})
            :ok
        end
      end)

    reference = :erlang.monitor(:process, worker, [{:alias, :demonitor}])
    send(worker, {:exnative_task_start, owner, reference})
    %Task{owner: owner, pid: worker, ref: reference, mfa: {:erlang, :apply, 2}}
  end

  def completed(result) do
    owner = self()
    reference = make_ref()
    send(owner, {reference, result})
    %Task{owner: owner, pid: nil, ref: reference, mfa: {Task, :completed, 1}}
  end

  def await(task), do: await(task, 5000)

  def await(%Task{owner: owner, ref: reference} = task, timeout)
      when timeout === :infinity or (is_integer(timeout) and timeout >= 0) do
    case self() === owner do
      true -> await_reply(task, reference, timeout)
      false -> wrong_owner(task)
    end
  end

  defp await_reply(task, reference, timeout) do
    receive do
      {^reference, result} ->
        Process.demonitor(reference, [:flush])
        result

      {:DOWN, ^reference, _, worker, :noconnection} ->
        terminate_await(disconnect_reason(worker), task, timeout)

      {:DOWN, ^reference, _, _, reason} ->
        terminate_await(reason, task, timeout)
    after
      timeout ->
        Process.demonitor(reference, [:flush])
        terminate_await(:timeout, task, timeout)
    end
  end

  defp terminate_await(reason, task, timeout), do: :erlang.exit({reason, {Task, :await, [task, timeout]}})

  def await_many(tasks), do: await_many(tasks, 5_000)

  def await_many(tasks, timeout)
      when timeout === :infinity or (is_integer(timeout) and timeout >= 0) do
    pending = task_references(tasks, true)
    {token, timer} = start_task_wait(timeout)
    collect_task_replies(tasks, timeout, pending, %{}, token, timer)
  end

  defp start_task_wait(timeout) do
    token = make_ref()

    timer =
      case timeout do
        :infinity -> nil
        milliseconds -> Process.send_after(self(), token, milliseconds)
      end

    {token, timer}
  end

  defp task_references(tasks, initial) do
    owner = self()

    Map.new(tasks, fn %Task{owner: task_owner, ref: reference} = task ->
      case task_owner === owner do
        true -> :ok
        false -> wrong_owner(task)
      end

      {reference, initial}
    end)
  end

  defp collect_task_replies(tasks, _timeout, pending, replies, token, timer)
       when map_size(pending) == 0 do
    cancel_task_wait(timer, token)
    Enum.map(tasks, fn %Task{ref: reference} -> Map.fetch!(replies, reference) end)
  end

  defp collect_task_replies(tasks, timeout, pending, replies, token, timer) do
    receive do
      ^token ->
        exit_await_many(:timeout, tasks, timeout, pending)

      {:DOWN, reference, _, worker, :noconnection} when :erlang.is_map_key(reference, pending) ->
        cancel_task_wait(timer, token)
        exit_await_many(disconnect_reason(worker), tasks, timeout, pending)

      {:DOWN, reference, _, _, reason} when :erlang.is_map_key(reference, pending) ->
        cancel_task_wait(timer, token)
        exit_await_many(reason, tasks, timeout, pending)

      {reference, result} when :erlang.is_map_key(reference, pending) ->
        Process.demonitor(reference, [:flush])
        pending = Map.delete(pending, reference)
        replies = Map.put(replies, reference, result)
        collect_task_replies(tasks, timeout, pending, replies, token, timer)
    end
  end

  defp cancel_task_wait(nil, _token), do: :ok

  defp cancel_task_wait(timer, token) do
    case Process.cancel_timer(timer) do
      false ->
        receive do
          ^token -> :ok
        end

      _milliseconds -> :ok
    end
  end

  defp exit_await_many(reason, tasks, timeout, pending) do
    Enum.each(Map.keys(pending), fn reference -> Process.demonitor(reference, [:flush]) end)
    :erlang.exit({reason, {Task, :await_many, [tasks, timeout]}})
  end

  def shutdown(task), do: shutdown(task, 5_000)
  def shutdown(%Task{pid: nil} = task, _), do: ignore(task)

  def shutdown(%Task{owner: owner, pid: worker, ref: reference} = task, mode)
      when is_pid(worker) do
    case owner === self() do
      true -> shutdown_owned(task, worker, reference, mode)
      false -> wrong_owner(task)
    end
  end

  defp shutdown_owned(task, worker, reference, :brutal_kill) do
    monitor = signal_shutdown(worker, :kill)
    outcome = await_shutdown(worker, reference, monitor, :brutal_kill, :infinity)
    shutdown_result(outcome, task, :brutal_kill)
  end

  defp shutdown_owned(task, worker, reference, timeout)
       when timeout === :infinity or (is_integer(timeout) and timeout >= 0) do
    monitor = signal_shutdown(worker, :shutdown)
    outcome = await_shutdown(worker, reference, monitor, :graceful, timeout)
    shutdown_result(outcome, task, timeout)
  end

  defp signal_shutdown(worker, signal) do
    monitor = Process.monitor(worker)
    caller = self()
    token = make_ref()

    guard = spawn(fn ->
      caller_monitor = Process.monitor(caller)

      receive do
        {:shutdown_delivered, ^token} -> :ok
        {:DOWN, ^caller_monitor, :process, ^caller, _} -> Process.exit(worker, signal)
      end
    end)

    Process.unlink(worker)
    Process.exit(worker, signal)
    send(guard, {:shutdown_delivered, token})
    monitor
  end

  defp await_shutdown(worker, reference, monitor, phase, timeout) do
    case shutdown_signal(reference, monitor, phase, timeout) do
      :deadline ->
        Process.exit(worker, :kill)
        shutdown_signal(reference, monitor, :timeout_kill, :infinity)

      outcome ->
        outcome
    end
  end

  defp shutdown_signal(reference, monitor, phase, timeout) do
    receive do
      {:DOWN, ^monitor, :process, process, :noproc} ->
        previous = original_task_exit(reference, process, phase)
        prefer_task_reply(reference, previous)

      {:DOWN, ^monitor, :process, process, reason} ->
        Process.demonitor(reference, [:flush])
        prefer_task_reply(reference, classified_shutdown(reason, process, phase))
    after
      timeout -> :deadline
    end
  end

  defp original_task_exit(reference, process, phase) do
    receive do
      {:DOWN, ^reference, _, _, reason} -> classified_shutdown(reason, process, phase)
    after
      0 ->
        Process.demonitor(reference, [:flush])
        {:down, process, :noproc}
    end
  end

  defp classified_shutdown(:shutdown, _, phase) when phase !== :brutal_kill, do: nil
  defp classified_shutdown(:killed, _, :brutal_kill), do: nil
  defp classified_shutdown(reason, process, _phase), do: {:down, process, reason}

  defp prefer_task_reply(reference, otherwise) do
    receive do
      {^reference, reply} -> {:ok, reply}
    after
      0 -> otherwise
    end
  end

  defp shutdown_result({:down, process, :noconnection}, task, mode) do
    :erlang.exit({disconnect_reason(process), {Task, :shutdown, [task, mode]}})
  end

  defp shutdown_result({:down, _, reason}, _task, _mode), do: {:exit, reason}
  defp shutdown_result(result, _task, _mode), do: result

  def yield(task), do: yield(task, 5000)

  def yield(%Task{owner: owner, ref: reference} = task, timeout)
      when timeout === :infinity or (is_integer(timeout) and timeout >= 0) do
    case self() === owner do
      true -> yield_reply(task, reference, timeout)
      false -> wrong_owner(task)
    end
  end

  defp yield_reply(task, reference, timeout) do
    receive do
      {^reference, result} ->
        Process.demonitor(reference, [:flush])
        {:ok, result}

      {:DOWN, ^reference, _, worker, :noconnection} ->
        :erlang.exit({disconnect_reason(worker), {Task, :yield, [task, timeout]}})

      {:DOWN, ^reference, _, _, reason} ->
        {:exit, reason}
    after
      timeout -> nil
    end
  end

  def yield_many(tasks), do: yield_many_options(tasks, [])

  def yield_many(tasks, timeout)
      when timeout === :infinity or (is_integer(timeout) and timeout >= 0) do
    yield_many_options(tasks, timeout: timeout)
  end

  def yield_many(tasks, options) when is_list(options), do: yield_many_options(tasks, options)

  defp yield_many_options(tasks, options) do
    replies = task_references(tasks, nil)
    count = map_size(replies)
    timeout = Keyword.get(options, :timeout, 5_000)
    action = Keyword.get(options, :on_timeout, :nothing)
    limit = yield_limit(Keyword.get(options, :limit, count), count)
    {token, timer} = start_task_wait(timeout)

    case collect_task_yields(limit, replies, token, timer) do
      {:remote, worker} ->
        :erlang.exit({disconnect_reason(worker), {Task, :yield_many, [tasks, timeout]}})

      {phase, replies} ->
        Enum.map(tasks, fn %Task{ref: reference} = task ->
          result = finish_yield(Map.fetch!(replies, reference), phase, action, task)
          {task, result}
        end)
    end
  end

  defp yield_limit(value, count) when is_integer(value), do: min(value, count)
  defp yield_limit(value, count) when is_float(value), do: min(value, count)
  defp yield_limit(_value, count), do: count

  defp next_yield_limit(value) when is_integer(value), do: value - 1
  defp next_yield_limit(value) when is_float(value), do: value - 1.0

  defp collect_task_yields(0, replies, token, timer) do
    cancel_task_wait(timer, token)
    {:ready, replies}
  end

  defp collect_task_yields(limit, replies, token, timer) when is_integer(limit) or is_float(limit) do
    receive do
      ^token ->
        {:expired, replies}

      {reference, result} when :erlang.is_map_key(reference, replies) ->
        Process.demonitor(reference, [:flush])
        collect_task_yields(next_yield_limit(limit), Map.put(replies, reference, {:ok, result}), token, timer)

      {:DOWN, reference, _, worker, :noconnection} when :erlang.is_map_key(reference, replies) ->
        cancel_task_wait(timer, token)
        {:remote, worker}

      {:DOWN, reference, _, _, reason} when :erlang.is_map_key(reference, replies) ->
        collect_task_yields(next_yield_limit(limit), Map.put(replies, reference, {:exit, reason}), token, timer)
    end
  end

  defp finish_yield(nil, :expired, action, task) do
    case action do
      :nothing -> nil
      :ignore -> ignore(task)
      :kill_task -> shutdown(task, :brutal_kill)
    end
  end

  defp finish_yield(value, _phase, _action, _task), do: value

  def ignore(%Task{owner: owner, pid: worker, ref: reference} = task) do
    case self() === owner do
      true -> ignore_reply(task, worker, reference)
      false -> wrong_owner(task)
    end
  end

  defp ignore_reply(task, worker, reference) do
    receive do
      {^reference, result} ->
        unlink_and_demonitor(worker, reference)
        {:ok, result}

      {:DOWN, ^reference, _, monitored, :noconnection} ->
        :erlang.exit({disconnect_reason(monitored), {Task, :ignore, [task]}})

      {:DOWN, ^reference, _, _, reason} ->
        {:exit, reason}
    after
      0 ->
        unlink_and_demonitor(worker, reference)
        nil
    end
  end

  defp unlink_and_demonitor(pid, reference) when is_pid(pid) do
    Process.unlink(pid)
    Process.demonitor(reference, [:flush])
  end

  defp unlink_and_demonitor(pid, reference) when pid === nil or pid === false do
    Process.demonitor(reference, [:flush])
  end

  defp disconnect_reason(pid) when is_pid(pid), do: {:nodedown, node(pid)}
  defp disconnect_reason({_, node}), do: {:nodedown, node}

  defp wrong_owner(task) do
    message = :erlang.iolist_to_binary([
      "task ", inspect(task), " must be queried from the owner but was queried from ", inspect(self())
    ])
    :erlang.error(ArgumentError.exception(message))
  end
end
