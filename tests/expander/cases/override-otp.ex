defmodule ErlangCallbacks do
  @behaviour :gen_server
  def init(n), do: {:ok, n}
  def handle_call(:read, _, n), do: {:reply, n, n}
  def handle_cast(:inc, n), do: {:noreply, n + 1}
  defoverridable :gen_server
  def handle_cast(:inc, n), do: super(:inc, n + 1)
end

defmodule ApplicationCallbacks do
  @behaviour Application
  def start(_, value), do: {:error, value}
  def stop(_), do: :ok
  defoverridable Application
  def start(kind, n), do: super(kind, n + 1)
end

defmodule SupervisorCallbacks do
  @behaviour Supervisor
  def init(_), do: :ignore
  defoverridable Supervisor
  def init(n), do: {n, super(n)}
end

defmodule CallbackRunner do
  def run do
    {:ok, pid} = :gen_server.start(ErlangCallbacks, 40, [])
    :ok = :gen_server.cast(pid, :inc)
    IO.inspect(:gen_server.call(pid, :read))
    :ok = :gen_server.stop(pid)
    IO.inspect(ApplicationCallbacks.start(:normal, 7))
    IO.inspect(ApplicationCallbacks.stop(:data))
    IO.inspect(SupervisorCallbacks.init(3))
  end
end
