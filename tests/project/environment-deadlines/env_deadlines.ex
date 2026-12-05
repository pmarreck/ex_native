defmodule EnvDeadlines do
  def native do
    IO.inspect(Application.put_env(:native_env, :deadline_value, :single, timeout: 5000))
    IO.inspect(:application.set_env([native_env: [deadline_value: :batch]], timeout: 5000))
    IO.inspect(:application.unset_env(:native_env, :deadline_value, 5000))
    IO.inspect(Application.get_env(:native_env, :deadline_value))
    IO.puts("complete")
  end

  def actor do
    compare(:raw_batch_zero, fn ->
      :application.set_env([native_env: [deadline_value: :batch]], timeout: 0)
    end)
    compare(:public_batch_zero, fn ->
      Application.put_all_env([native_env: [deadline_value: :batch]], timeout: 0)
    end)
    compare(:raw_single_zero, fn ->
      :application.set_env(:native_env, :deadline_value, :single, 0)
    end)
    compare(:public_single_zero, fn ->
      Application.put_env(:native_env, :deadline_value, once(), timeout: 0)
    end)
    compare(:raw_delete_zero, fn ->
      :application.unset_env(:native_env, :deadline_value, timeout: 0)
    end)
    compare(:public_delete_zero, fn ->
      Application.delete_env(:native_env, :deadline_value, timeout: 0)
    end)
    compare(:raw_batch_positive, fn ->
      :application.set_env([native_env: [deadline_value: :batch]], timeout: 5)
    end)
    compare(:public_batch_positive, fn ->
      Application.put_all_env([native_env: [deadline_value: :batch]], timeout: 5)
    end)
    compare(:raw_single_positive, fn ->
      :application.set_env(:native_env, :deadline_value, :single, 5)
    end)
    compare(:public_single_positive, fn ->
      Application.put_env(:native_env, :deadline_value, :single, timeout: 5)
    end)
    compare(:raw_delete_positive, fn ->
      :application.unset_env(:native_env, :deadline_value, timeout: 5)
    end)
    compare(:public_delete_positive, fn ->
      Application.delete_env(:native_env, :deadline_value, timeout: 5)
    end)
    queued_lifecycle()
    IO.puts("complete")
  end

  defp queued_lifecycle do
    :ok = Application.unload(:env_helper)
    :ok = :sys.suspend(:application_controller)
    try do
      IO.inspect(timed_reply(fn ->
        Application.put_all_env(
          [env_helper: [level: batch_value()], native_env: [deadline_value: :restored, marker: 21]],
          [{:timeout, 0}, {:timeout, 5000}, {:persistent, true}, {:persistent, false}]
        )
      end))
      IO.inspect(Application.get_env(:env_helper, :level))
    after
      :ok = :sys.resume(:application_controller)
    end

    IO.inspect(Application.ensure_all_started(:env_helper))
    IO.inspect(:application.get_env(:env_helper, :level))
    IO.inspect(Application.get_env(:native_env, :deadline_value))
    IO.inspect(Application.unload(:env_helper))
  end

  defp compare(label, submit) do
    :ok = Application.put_env(:native_env, :deadline_value, :old)
    :ok = :sys.suspend(:application_controller)
    try do
      IO.inspect(label)
      IO.inspect(timed_reply(submit))
      IO.inspect(Application.get_env(:native_env, :deadline_value))
    after
      :ok = :sys.resume(:application_controller)
    end

    :ok = Application.put_env(:native_env, :deadline_barrier, :processed)
    IO.inspect(Application.get_env(:native_env, :deadline_value))
  end

  defp timed_reply(submit) do
    submit.()
  catch
    :exit, {:timeout, reason} -> reason
  end

  defp once do
    IO.puts("value evaluated")
    "single"
  end

  defp batch_value do
    IO.puts("batch value evaluated")
    13
  end
end
