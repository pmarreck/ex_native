defmodule NativeOtpFixture.Dependency.Application do
  @behaviour Application

  def start(:normal, []) do
    IO.puts("dependency started")
    Supervisor.start_link([], strategy: :one_for_one)
  end

  def stop(_state), do: :ok
end
