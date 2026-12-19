defmodule ConditionalChild do
  use GenServer

  def child_spec({parent, true}) do
    IO.puts("permanent")
    %{id: :conditional, restart: :permanent, shutdown: :infinity,
      start: {__MODULE__, :start_link, [parent, :conditional]}}
  end
  def child_spec({parent, false}) do
    IO.puts("temporary")
    %{id: :conditional, restart: :temporary, shutdown: :brutal_kill,
      start: {__MODULE__, :start_link, [parent, :conditional]}}
  end

  def start_link(parent, id), do: GenServer.start_link(__MODULE__, {parent, id})

  @impl GenServer
  def init({parent, id}) do
    send(parent, {:ready, id, self()})
    {:ok, id}
  end
end

defmodule RestartPolicy do
  def run do
    Process.flag(:trap_exit, true)
    supervise(false)
    supervise(true)
  end

  defp supervise(keep) do
    children = [
      {ConditionalChild, {self(), keep}},
      %{id: :trigger, start: {ConditionalChild, :start_link, [self(), :trigger]}}
    ]
    {:ok, root} = Supervisor.start_link(children, strategy: :one_for_all, max_restarts: 1)
    first = trigger()
    :ok = GenServer.stop(first)
    second = trigger()
    :ok = GenServer.stop(second)
    receive do
      {:EXIT, ^root, :shutdown} -> IO.puts("shutdown")
    end
  end

  @spec trigger() :: pid()
  defp trigger do
    receive do
      {:ready, :conditional, _} ->
        IO.puts("conditional")
        trigger()
      {:ready, :trigger, pid} ->
        IO.puts("trigger")
        pid
    end
  end
end
