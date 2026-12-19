defmodule Rollback do
  use GenServer
  def start_link(arg), do: GenServer.start_link(__MODULE__, arg)
  @impl true
  def init(:failed), do: {:stop, :nope}
  def init(:ok), do: {:ok, :running}
  def run do
    Process.flag(:trap_exit, true)
    {:error, {:timeout_value, [{:supervisor, :shutdown, 1, _} | _]}} = Supervisor.start_link([
      %{id: :child, start: {__MODULE__, :start_link, [:ok]}, shutdown: 4294967296},
      %{id: :broken, start: {__MODULE__, :start_link, [:failed]}}
    ], strategy: :one_for_one)
    IO.puts("rollback")
    receive do
      {:EXIT, _, _} -> IO.puts("unexpected exit")
    after
      0 -> IO.puts("no exit")
    end
  end
end
