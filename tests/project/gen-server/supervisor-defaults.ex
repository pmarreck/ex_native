defmodule BareTree do
  use Supervisor
  def init(flags), do: {:ok, {flags, []}}
end

defmodule StartBare do
  def run do
    Process.flag(:trap_exit, true)
    {:ok, first} = Supervisor.start_link(BareTree, %{})
    IO.inspect(Supervisor.stop(first))
    {:ok, second} = Supervisor.start_link(BareTree, %{strategy: :rest_for_one})
    IO.inspect(Supervisor.stop(second))
    {:ok, third} = Supervisor.start_link(BareTree, %{intensity: 1180591620717411303424})
    IO.inspect(Supervisor.stop(third))
    IO.inspect(Supervisor.start_link(BareTree, %{period: -1180591620717411303424}))
  end
end
