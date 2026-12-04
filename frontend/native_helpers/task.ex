defmodule ExNative.Std.Task do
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
end
