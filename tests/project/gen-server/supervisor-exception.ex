defmodule CrashTree do
  use Supervisor
  def init(reason) do
    if reason == :crash do
      raise "init failed"
    else
      Supervisor.init([], strategy: :one_for_one)
    end
  end
end

defmodule CrashStart do
  def run do
    Process.flag(:trap_exit, true)
    result = Supervisor.start_link(CrashTree, :crash, name: :tree)
    case result do
      {:error, {%RuntimeError{message: reason}, _stack}} -> IO.inspect(reason)
      _ -> IO.puts("wrong reason")
    end
    IO.inspect(Process.whereis(:tree))
  end
end
