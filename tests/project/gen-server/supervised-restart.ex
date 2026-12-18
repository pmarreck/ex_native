defmodule WithoutArguments do
  def child_spec(arg) do
    IO.inspect({:spec, arg})
    %{id: __MODULE__, start: {__MODULE__, :start, []}}
  end

  def start do
    IO.puts("zero")
    :ignore
  end
end

defmodule SeveralArguments do
  def child_spec(value) do
    IO.inspect(:several)
    %{id: :many, start: {__MODULE__, :start, [:answer, value + 1, "ready"]}}
  end

  def start(tag, n, payload) do
    IO.inspect({tag, n + 1, byte_size(payload)})
    :ignore
  end
end

defmodule RestartChild do
  use GenServer

  def child_spec(parent) do
    IO.puts("child_spec")
    %{id: :worker, start: {__MODULE__, :start, [parent, 41]}}
  end

  def start(parent, value), do: GenServer.start_link(__MODULE__, {parent, value})
  @impl GenServer
  def init({parent, value}) do
    send(parent, {:ready, self(), value + 1})
    {:ok, value}
  end
end

defmodule Restart do
  def run do
    Process.flag(:trap_exit, true)
    {:ok, root} = Supervisor.start_link([
      WithoutArguments,
      {SeveralArguments, IO.inspect(40)},
      {RestartChild, self()}
    ], strategy: :one_for_one, max_restarts: 1)
    first = ready()
    :ok = GenServer.stop(first)
    second = ready()
    IO.inspect(first != second)
    :ok = GenServer.stop(second)
    receive do
      {:EXIT, ^root, :shutdown} -> IO.puts("shutdown")
    end
  end

  defp ready do
    receive do
      {:ready, pid, n} when is_pid(pid) and is_integer(n) ->
        IO.inspect(n)
        pid
    end
  end
end
