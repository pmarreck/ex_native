defmodule AgentOptions do
  @opts [id: :first, id: :second, shutdown: 55]
  use Agent, @opts
end

defmodule ServerOptions do
  @opts [id: {:server, 5}, restart: :temporary]
  use GenServer, @opts
  @impl true
  def init(arg), do: {:ok, arg}
end

defmodule TaskOptions do
  use Task, Keyword.put([id: :old], :id, :new)
end

defmodule OptionsClient do
  def run do
    a = AgentOptions.child_spec(:a)
    b = ServerOptions.child_spec(:b)
    c = TaskOptions.child_spec(:c)
    IO.inspect({a.id, a.shutdown, b.id, b.restart, c.id, c.restart})
  end
end

defmodule MapSpec do
  use Agent, Keyword.put([], :id, :ok)
  def run do
    IO.inspect(child_spec(:a))
    IO.inspect(Supervisor.child_spec(%{}, id: :done))
  end
end

defmodule InvalidKey do
  use Task, unknown: true
  def run do
    try do
      IO.inspect(child_spec(:a))
    rescue
      e in ArgumentError -> IO.puts(e.message)
    end
    value = Supervisor.child_spec(%{}, id: :one, id: :two, significant: false)
    IO.inspect({value.id, value.significant})
  end
end

defmodule SpecWorker do
  use Task
end

defmodule SpecClient do
  def run do
    a = Supervisor.child_spec(SpecWorker, id: :changed)
    b = Supervisor.child_spec({SpecWorker, :other}, restart: :permanent)
    IO.inspect({a.id, a.start})
    IO.inspect({b.id, b.start, b.restart})
  end
end

defmodule EffectSpec do
  def child_spec(x) do
    IO.inspect({:called, x})
    %{id: :original, start: {__MODULE__, :start_link, [x]}}
  end
end

defmodule ChildOrder do
  def run do
    a = Supervisor.child_spec(%{id: IO.inspect(1)}, id: IO.inspect(2), id: IO.inspect(3))
    IO.inspect(a)
    b = Supervisor.child_spec({EffectSpec, IO.inspect(4)}, id: IO.inspect(5))
    IO.inspect({b.id, b.start})
    try do
      Supervisor.child_spec(%{id: IO.inspect(6)}, unknown: IO.inspect(7), id: IO.inspect(8))
    rescue
      e in ArgumentError -> IO.puts(e.message)
    end
  end
end

defmodule ChildChecks do
  def run do
    OptionsClient.run()
    MapSpec.run()
    InvalidKey.run()
    SpecClient.run()
    ChildOrder.run()
  end
end
