defmodule Child do
  def child_spec(parent) do
    %{id: :alias, start: {__MODULE__, :start_link, [parent, :alias_spec]}}
  end
  def start_link(parent, role) do
    send(parent, {:alias, role})
    :ignore
  end
end

defmodule :Child do
  def child_spec(parent) do
    %{id: :raw, start: {__MODULE__, :start_link, [parent, :raw_spec]}}
  end
  def start_link(parent, role) do
    send(parent, {:raw, role})
    :ignore
  end
end

defmodule SupervisorIdentity do
  def run do
    Process.flag(:trap_exit, true)
    {:ok, pid} =
      Supervisor.start_link([
        {Child, self()},
        {:Child, self()},
        %{id: :direct, start: {:Child, :start_link, [self(), Child]}}
      ], strategy: :one_for_one)
    receive do first -> IO.inspect(first) end
    receive do second -> IO.inspect(second) end
    receive do last -> IO.inspect(last) end
    true = Process.exit(pid, :shutdown)
    receive do {:EXIT, ^pid, reason} -> IO.inspect(reason) end
  end
end
