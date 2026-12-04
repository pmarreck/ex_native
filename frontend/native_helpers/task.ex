Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Task do
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  @moduledoc false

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
