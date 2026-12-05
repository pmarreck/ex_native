defmodule NativeAppStartup.Dependency do
  @behaviour Application

  def start(:normal, []) do
    IO.puts("dependency started")
    case Application.get_env(:native_app_dep, :observe_parent, false) do
      true -> IO.inspect({:parent_loaded, Application.spec(:native_app_startup, :vsn)})
      false -> :ok
    end
    {:ok, owner} = Supervisor.start_link([], strategy: :one_for_one)
    true = Process.register(owner, :native_app_owner)
    {:ok, owner}
  end

  def stop(_state), do: :ok
end
