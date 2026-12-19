defmodule AgentWorker do
  use Agent, id: :agent, shutdown: 50
end

defmodule TaskWorker do
  use Task, id: :temporary
end

defmodule ServiceTree do
  use Supervisor, id: :tree, restart: :transient
  @impl true
  def init(_), do: :ignore
end

defmodule DynamicTree do
  use DynamicSupervisor, shutdown: :infinity
  @impl true
  def init(_), do: :ignore
  def child_spec(arg), do: Map.put(super(arg), :id, :changed)
end

defmodule ChildDefaults do
  def run do
    a = AgentWorker.child_spec(:a)
    b = TaskWorker.child_spec(:b)
    c = ServiceTree.child_spec(:c)
    d = DynamicTree.child_spec(:d)
    IO.inspect({a.id, a.shutdown, a.start})
    IO.inspect({b.id, b.restart, b.start})
    IO.inspect({c.id, c.type, c.restart, c.start})
    IO.inspect({d.id, d.type, d.shutdown, d.start})
  end
end
