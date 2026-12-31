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

# These providers generate independent child_spec/1 bodies (decision 0010).
# Exercise the public functions on the same inputs as pinned Elixir.
# A computed value must run at definition time. Output during a later
# lookup would change the runtime transcript, even for a discarded key.
defmodule PlainAgent do
  use Agent
end

defmodule ConfiguredAgent do
  use Agent,
    id: (IO.puts("first"); :old),
    shutdown: (IO.puts("middle"); 511),
    id: (IO.puts("last"); {:worker, [], nil})
end

defmodule ComputedAgent do
  use Agent, Keyword.put([id: :old], :id, (IO.puts("computed"); {:worker, [], nil}))
end

defmodule InvalidAgent do
  use Agent,
    id: (IO.puts("first"); :old),
    unknown_option: (IO.puts("middle"); 1),
    id: (IO.puts("last"); :new)
end

defmodule PlainTask do
  use Task
end

defmodule ConfiguredTask do
  use Task,
    id: (IO.puts("first"); :old),
    shutdown: (IO.puts("middle"); 511),
    id: (IO.puts("last"); {:worker, [], nil})
end

defmodule ComputedTask do
  use Task, Keyword.put([id: :old], :id, (IO.puts("computed"); {:worker, [], nil}))
end

defmodule InvalidTask do
  use Task,
    id: (IO.puts("first"); :old),
    unknown_option: (IO.puts("middle"); 1),
    id: (IO.puts("last"); :new)
end

defmodule PlainGenServer do
  use GenServer
  @impl true
  def init(arg), do: {:ok, arg}
end

defmodule ConfiguredGenServer do
  use GenServer,
    id: (IO.puts("first"); :old),
    shutdown: (IO.puts("middle"); 511),
    id: (IO.puts("last"); {:worker, [], nil})
  @impl true
  def init(arg), do: {:ok, arg}
end

defmodule ComputedGenServer do
  use GenServer, Keyword.put([id: :old], :id, (IO.puts("computed"); {:worker, [], nil}))
  @impl true
  def init(arg), do: {:ok, arg}
end

defmodule InvalidGenServer do
  use GenServer,
    id: (IO.puts("first"); :old),
    unknown_option: (IO.puts("middle"); 1),
    id: (IO.puts("last"); :new)
  @impl true
  def init(arg), do: {:ok, arg}
end

defmodule PlainSupervisor do
  use Supervisor
  @impl true
  def init(_), do: :ignore
end

defmodule ConfiguredSupervisor do
  use Supervisor,
    id: (IO.puts("first"); :old),
    shutdown: (IO.puts("middle"); 511),
    id: (IO.puts("last"); {:worker, [], nil})
  @impl true
  def init(_), do: :ignore
end

defmodule ComputedSupervisor do
  use Supervisor, Keyword.put([id: :old], :id, (IO.puts("computed"); {:worker, [], nil}))
  @impl true
  def init(_), do: :ignore
end

defmodule InvalidSupervisor do
  use Supervisor,
    id: (IO.puts("first"); :old),
    unknown_option: (IO.puts("middle"); 1),
    id: (IO.puts("last"); :new)
  @impl true
  def init(_), do: :ignore
end

defmodule PlainDynamicSupervisor do
  use DynamicSupervisor
  @impl true
  def init(_), do: :ignore
end

defmodule ConfiguredDynamicSupervisor do
  use DynamicSupervisor,
    id: (IO.puts("first"); :old),
    shutdown: (IO.puts("middle"); 511),
    id: (IO.puts("last"); {:worker, [], nil})
  @impl true
  def init(_), do: :ignore
end

defmodule ComputedDynamicSupervisor do
  use DynamicSupervisor, Keyword.put([id: :old], :id, (IO.puts("computed"); {:worker, [], nil}))
  @impl true
  def init(_), do: :ignore
end

defmodule InvalidDynamicSupervisor do
  use DynamicSupervisor,
    id: (IO.puts("first"); :old),
    unknown_option: (IO.puts("middle"); 1),
    id: (IO.puts("last"); :new)
  @impl true
  def init(_), do: :ignore
end

defmodule ChildProviders do
  def run do
    observe("Agent", "plain", PlainAgent.child_spec(:plain))
    observe("Agent", "one", ConfiguredAgent.child_spec(:one))
    observe("Agent", "two", ConfiguredAgent.child_spec(:two))
    observe("Agent", "computed-one", ComputedAgent.child_spec(:one))
    observe("Agent", "computed-two", ComputedAgent.child_spec(:two))
    check_invalid("Agent", &InvalidAgent.child_spec/1)
    observe("Task", "plain", PlainTask.child_spec(:plain))
    observe("Task", "one", ConfiguredTask.child_spec(:one))
    observe("Task", "two", ConfiguredTask.child_spec(:two))
    observe("Task", "computed-one", ComputedTask.child_spec(:one))
    observe("Task", "computed-two", ComputedTask.child_spec(:two))
    check_invalid("Task", &InvalidTask.child_spec/1)
    observe("GenServer", "plain", PlainGenServer.child_spec(:plain))
    observe("GenServer", "one", ConfiguredGenServer.child_spec(:one))
    observe("GenServer", "two", ConfiguredGenServer.child_spec(:two))
    observe("GenServer", "computed-one", ComputedGenServer.child_spec(:one))
    observe("GenServer", "computed-two", ComputedGenServer.child_spec(:two))
    check_invalid("GenServer", &InvalidGenServer.child_spec/1)
    observe("Supervisor", "plain", PlainSupervisor.child_spec(:plain))
    observe("Supervisor", "one", ConfiguredSupervisor.child_spec(:one))
    observe("Supervisor", "two", ConfiguredSupervisor.child_spec(:two))
    observe("Supervisor", "computed-one", ComputedSupervisor.child_spec(:one))
    observe("Supervisor", "computed-two", ComputedSupervisor.child_spec(:two))
    check_invalid("Supervisor", &InvalidSupervisor.child_spec/1)
    observe("DynamicSupervisor", "plain", PlainDynamicSupervisor.child_spec(:plain))
    observe("DynamicSupervisor", "one", ConfiguredDynamicSupervisor.child_spec(:one))
    observe("DynamicSupervisor", "two", ConfiguredDynamicSupervisor.child_spec(:two))
    observe("DynamicSupervisor", "computed-one", ComputedDynamicSupervisor.child_spec(:one))
    observe("DynamicSupervisor", "computed-two", ComputedDynamicSupervisor.child_spec(:two))
    check_invalid("DynamicSupervisor", &InvalidDynamicSupervisor.child_spec/1)
  end

  defp observe(provider, action, result) do
    IO.inspect(result)
    IO.puts("child provider: #{provider} #{action}")
  end

  defp check_invalid(provider, specification) do
    IO.inspect({:request, provider})
    try do
      specification.(:bad)
      raise "child_spec accepted an unknown option"
    rescue
      error in ArgumentError -> observe(provider, "rejected", error.message)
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
    ChildProviders.run()
  end
end
