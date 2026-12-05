defmodule EnvRuntimeOptions do
  def native do
    [duration, selected] = System.argv()
    timeout = timeout(duration)
    persistent = selected === "persist"
    single_options = options(timeout, persistent)
    IO.inspect(Application.put_env(:env_helper, :level, 43, single_options))
    IO.inspect(Application.get_env(:env_helper, :level))
    IO.inspect(Application.load(:env_helper))
    IO.inspect(Application.get_env(:env_helper, :level))
    IO.inspect(Application.delete_env(:env_helper, :level, single_options))
    IO.inspect(Application.unload(:env_helper))
    IO.inspect(Application.load(:env_helper))
    IO.inspect(Application.get_env(:env_helper, :level))
    IO.inspect(:application.set_env([native_env: [deadline_value: :batch]], single_options))
    IO.inspect(:application.get_env(:native_env, :deadline_value))
    IO.inspect(:application.unset_env(:native_env, :deadline_value, timeout))
    IO.inspect(:application.get_env(:native_env, :deadline_value))
    properties =
      case selected do
        "persist" -> [:persistent, {:persistent, false}, {:timeout, timeout}]
        "transient" -> [{:persistent, :unused, :mask}, {:persistent, true}, {:timeout, timeout}]
      end

    IO.inspect(:application.set_env(:env_helper, :level, 88, properties))
    IO.inspect(Application.unload(:env_helper))
    IO.inspect(Application.load(:env_helper))
    IO.inspect(Application.get_env(:env_helper, :level))
    IO.puts("complete")
  end

  def actor do
    [duration] = System.argv()
    timeout = String.to_integer(duration)
    compare(:public_single, fn ->
      Application.put_env(:native_env, :deadline_value, single_value(), options(timeout, false))
    end)
    compare(:raw_single, fn ->
      :application.set_env(:native_env, :deadline_value, :raw, timeout)
    end)
    compare(:public_batch, fn ->
      Application.put_all_env([native_env: [deadline_value: :batch]], options(timeout, false))
    end)
    compare(:raw_delete, fn ->
      :application.unset_env(:native_env, :deadline_value, options(timeout, false))
    end)
    IO.puts("complete")
  end

  def invalid do
    [name] = System.argv()
    timeout = case name do
      "negative" -> -1
      "atom" -> :invalid_timeout
    end
    IO.inspect(observe(fn -> :application.set_env(:native_env, :deadline_value, :raw, timeout) end))
    IO.inspect(observe(fn -> Application.put_env(:native_env, :deadline_value, :public, options(timeout, false)) end))
    IO.inspect(observe(fn -> Application.put_all_env([native_env: [deadline_value: :batch]], options(timeout, false)) end))
    IO.inspect(Application.get_env(:native_env, :deadline_value))
    IO.puts("complete")
  end

  defp compare(label, submit) do
    :ok = Application.put_env(:native_env, :deadline_value, :old)
    :ok = :sys.suspend(:application_controller)
    try do
      IO.inspect(label)
      IO.inspect(observe(submit))
      IO.inspect(Application.get_env(:native_env, :deadline_value))
    after
      :ok = :sys.resume(:application_controller)
    end
    :ok = Application.put_env(:native_env, :deadline_barrier, :processed)
    IO.inspect(Application.get_env(:native_env, :deadline_value))
  end

  defp observe(submit) do
    submit.()
  catch
    :exit, reason -> {:exit, reason}
    :error, reason -> {:error, reason}
  end

  defp timeout("infinity"), do: :infinity
  defp timeout(text), do: String.to_integer(text)

  defp options(timeout, persistent) do
    IO.puts("options evaluated")
    [{:timeout, timeout}, {:persistent, persistent}, {:timeout, 5000}, {:persistent, true}]
  end

  defp single_value do
    IO.puts("value evaluated")
    :single
  end
end
