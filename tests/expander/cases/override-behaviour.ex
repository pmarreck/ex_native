defmodule ServerOverrides do
  alias GenServer, as: Behaviour
  @behaviour Behaviour
  @impl Behaviour
  def init(n), do: {:ok, n + 1}
  @impl Behaviour
  def handle_call(:read, _, n), do: {:reply, n, n}
  def unrelated(n), do: n
  defoverridable Behaviour
  @impl Behaviour
  def init(n), do: super(n * 2)
  @impl Behaviour
  def handle_call(:read, from, n), do: super(:read, from, n + 3)
end

defmodule BehaviourClient do
  def run do
    {:ok, pid} = GenServer.start(ServerOverrides, 19)
    IO.inspect(GenServer.call(pid, :read))
    IO.inspect(:gen_server.call(pid, :read))
    IO.inspect(ServerOverrides.unrelated(:ok))
    :ok = GenServer.stop(pid)
  end
end
