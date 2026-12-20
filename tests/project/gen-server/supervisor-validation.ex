defmodule ValidateTree do
  use Supervisor
  def init(options), do: Supervisor.init([], options)
end

defmodule ValidateStart do
  def run do
    Process.flag(:trap_exit, true)
    IO.inspect(Supervisor.start_link(ValidateTree, [strategy: 27], name: :tree))
    IO.inspect(Process.whereis(:tree))
    IO.inspect(Supervisor.start_link(ValidateTree, [strategy: :one_for_one, max_restarts: :bad]))
    IO.inspect(Supervisor.start_link(ValidateTree, [strategy: :one_for_one, max_seconds: :bad]))
    IO.inspect(Supervisor.start_link(ValidateTree, [strategy: :one_for_one, auto_shutdown: 21]))
    IO.inspect(Supervisor.start_link(ValidateTree, [strategy: :one_for_one, max_restarts: -1]))
    IO.inspect(Supervisor.start_link(ValidateTree, [strategy: :one_for_one, max_seconds: 0]))
  end
end
