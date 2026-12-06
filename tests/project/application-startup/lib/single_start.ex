defmodule NativeAppSingleStart do
  def main do
    IO.inspect({:builtin, Application.start(:elixir)})
    IO.inspect({:needs_dependency, Application.start(:native_app_startup)})
    IO.inspect({:dependency_start, :application.start(:native_app_dep)})
    IO.inspect({:dependency_ensure, :application.ensure_started(:native_app_dep, :transient)})
    IO.inspect({:callback_error, Application.start(:native_app_startup)})
    :ok = Application.put_env(:native_app_startup, :enabled, true)
    IO.inspect({:start, :application.start(:native_app_startup, :permanent)})
    IO.inspect({:already_started, Application.start(:native_app_startup, :temporary)})
    IO.inspect({:ensure_started, Application.ensure_started(:native_app_startup)})
    IO.inspect({:raw_ensure_started, :application.ensure_started(:native_app_startup)})
    IO.inspect({:raw_ensure_all_started, :application.ensure_all_started(:native_app_startup)})
    IO.inspect({:stop, Application.stop(:native_app_startup)})
    IO.inspect({:dependency_retained, is_pid(Process.whereis(:native_app_owner))})
    IO.inspect({:restart, Application.ensure_started(:native_app_startup, :temporary)})
    IO.puts("completed")
  end
end
