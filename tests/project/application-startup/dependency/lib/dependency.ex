defmodule NativeAppStartup.Dependency do
  @behaviour Application

  def start(:normal, []) do
    IO.puts("dependency started")
    {:ok, owner} = Supervisor.start_link([], strategy: :one_for_one)
    true = Process.register(owner, :native_app_owner)
    {:ok, owner}
  end

  def stop(_state), do: :ok
end
