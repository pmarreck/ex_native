defmodule NativeAppSerialStart do
  def main do
    IO.inspect({:empty, Application.ensure_all_started([], type: :transient, mode: :serial)})
    :ok = Application.put_env(:native_app_startup, :enabled, true)
    IO.inspect({:many, :application.ensure_all_started(
      [:native_app_dep, :native_app_startup, :native_app_dep], :temporary, :serial)})
    IO.inspect({:repeat, Application.ensure_all_started(
      [:native_app_startup, :native_app_dep], mode: :serial)})
    :ok = Application.stop(:native_app_startup)
    :ok = Application.stop(:native_app_dep)
    :ok = Application.put_env(:native_app_startup, :enabled, false)
    IO.inspect({:failed, Application.ensure_all_started(
      [:native_app_dep, :native_app_startup], type: :temporary, mode: :serial)})
    IO.inspect({:dependency_released, Process.whereis(:native_app_owner) === nil})
    IO.puts("completed")
  end
end
