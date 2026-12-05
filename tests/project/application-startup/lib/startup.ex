defmodule NativeAppStartup.Boot do
  @behaviour Application

  def start(:normal, limit) do
    case Application.get_env(:native_app_startup, :exit_start, false) do
      true -> exit(:normal)
      false -> start_root(limit)
    end
  end

  defp start_root(limit) do
    case Application.get_env(:native_app_startup, :enabled) do
      true ->
        IO.puts("application started")
        IO.inspect(limit)
        Supervisor.start_link([], strategy: :one_for_one)
      false ->
        IO.puts("application refused startup")
        {:error, :intentional}
    end
  end

  def stop(_state), do: :ok
end

defmodule NativeAppStartup do
  def metadata do
    Application.load(:native_app_startup)
    Application.load(:native_app_dep)
    IO.inspect(:application.get_key(:native_app_startup, :description))
    IO.inspect(:application.get_key(:native_app_startup, :id))
    IO.inspect(:application.get_key(:native_app_startup, :vsn))
    IO.inspect(:application.get_key(:native_app_startup, :modules))
    IO.inspect(:application.get_key(:native_app_startup, :maxP))
    IO.inspect(:application.get_key(:native_app_startup, :maxT))
    IO.inspect(:application.get_key(:native_app_startup, :registered))
    IO.inspect(:application.get_key(:native_app_startup, :included_applications))
    IO.inspect(:application.get_key(:native_app_startup, :optional_applications))
    IO.inspect(:application.get_key(:native_app_startup, :applications))
    IO.inspect(:application.get_key(:native_app_startup, :mod))
    IO.inspect(:application.get_key(:native_app_startup, :start_phases))
    IO.inspect(:application.get_key(:native_app_startup, :unknown))
    IO.inspect(:application.get_key(:missing_application, :vsn))
    IO.inspect(Application.spec(:native_app_startup, :vsn))
    IO.inspect(Application.spec(:native_app_startup, :mod))
    IO.inspect(Application.spec(:missing_application, :vsn))
    IO.inspect(:application.get_application(NativeAppStartup.Boot))
    IO.inspect(:application.get_application(NativeAppStartup.Dependency))
    IO.inspect(:application.get_application(:missing_module))
    IO.inspect(Application.get_application(NativeAppStartup.Boot))
    IO.inspect(Application.get_application(NativeAppStartup.Dependency))
    IO.inspect(Application.get_application(:missing_module))
  end

  def main do
    :ok = Application.put_env(:native_app_startup, :exit_start, true)
    {:error, {:native_app_startup, {{:EXIT, :normal}, {NativeAppStartup.Boot, :start, [:normal, 17]}}}} =
      Application.ensure_all_started(:native_app_startup, :transient)
    IO.inspect(Process.whereis(:native_app_owner) == nil)
    :ok = Application.put_env(:native_app_startup, :exit_start, false)
    failed_start()
    IO.inspect(Process.whereis(:native_app_owner) == nil)
    IO.inspect(Application.ensure_all_started(:native_app_dep))
    owner = Process.whereis(:native_app_owner)
    failed_start()
    IO.inspect(Process.whereis(:native_app_owner) == owner)
    :ok = Application.put_env(:native_app_startup, :enabled, true)
    IO.inspect(Application.ensure_all_started(:native_app_startup, :temporary))
    IO.inspect(Application.ensure_all_started(:native_app_startup))
    IO.inspect(Process.whereis(:native_app_owner) == owner)
  end

  def lifecycle do
    :ok = Application.put_env(:native_app_startup, :enabled, true, persistent: true)
    :ok = Application.put_env(:native_app_dep, :observe_parent, true)
    IO.inspect(Application.unload(:native_app_startup))
    IO.inspect(Application.ensure_all_started(:native_app_startup))
    IO.inspect(Application.unload(:native_app_startup))
    IO.puts("lifecycle complete")
  end

  defp failed_start do
    {:error, {:native_app_startup, reason}} = Application.ensure_all_started(:native_app_startup)
    case reason do
      {:intentional, {NativeAppStartup.Boot, :start, [:normal, 17]}} ->
        IO.puts("startup failure carried callback and arguments")
      other -> IO.inspect(other)
    end
  end
end
