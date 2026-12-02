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

  defp failed_start do
    {:error, {:native_app_startup, reason}} = Application.ensure_all_started(:native_app_startup)
    case reason do
      {:intentional, {NativeAppStartup.Boot, :start, [:normal, 17]}} ->
        IO.puts("startup failure carried callback and arguments")
      other -> IO.inspect(other)
    end
  end
end
