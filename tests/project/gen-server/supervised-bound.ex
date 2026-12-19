defmodule BoundChild do
  def child_spec({label, n}) do
    IO.inspect({:spec, label == BoundChild})
    %{id: :ignored, start: {__MODULE__, :start_link, [n]}}
  end

  def start_link(n) do
    IO.inspect({:started, n})
    :ignore
  end
end

defmodule BoundSupervisor do
  def run do
    Process.flag(:trap_exit, true)
    children = [
      {BoundChild, {BoundChild, IO.inspect(41)}},
      %{id: :another, start: {BoundChild, :start_link, [IO.inspect(42)]}}
    ]
    IO.inspect(length(children))
    {:ok, first} = Supervisor.start_link(children, strategy: :one_for_one)
    stop(first)
    {:ok, second} = Supervisor.start_link(children, strategy: :one_for_one)
    stop(second)
    IO.inspect(length(children))
  end

  defp stop(pid) do
    Process.exit(pid, :shutdown)
    receive do
      {:EXIT, ^pid, :shutdown} -> :ok
    end
  end
end
