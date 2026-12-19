defmodule DefaultChild do
  use GenServer
  def start_link(arg), do: GenServer.start_link(__MODULE__, arg, name: :default_child)
  @impl GenServer
  def init(arg) do
    IO.inspect({:default, arg})
    {:ok, arg}
  end
end

defmodule ConfiguredChild do
  @options [id: :configured, restart: :temporary, shutdown: 500]
  use GenServer, @options
  def start_link(arg), do: GenServer.start_link(__MODULE__, arg, name: :configured_child, timeout: 10)
  @impl GenServer
  def init(:blocked) do
    receive do
      :release -> {:ok, :released}
    end
  end
end

defmodule CustomChild do
  def child_spec({caller, value}) do
    IO.inspect({:spec, self() == caller})
    %{id: :custom, start: {__MODULE__, :begin, [value + 1]}}
  end

  def begin(n) do
    IO.inspect({:begin, n})
    :ignore
  end
end

defmodule Children do
  def run do
    Process.flag(:trap_exit, true)
    case Supervisor.start_link([
      DefaultChild,
      {CustomChild, {self(), IO.inspect(41)}},
      {ConfiguredChild, IO.inspect(:blocked)}
    ], strategy: :one_for_one, name: IO.inspect(:group)) do
      {:error, {:shutdown, {:failed_to_start_child, :configured, :timeout}}} -> IO.puts("timed out")
      _ -> IO.puts("wrong return")
    end
    IO.inspect(:erlang.whereis(:default_child))
    IO.inspect(:erlang.whereis(:configured_child))
  end
end
