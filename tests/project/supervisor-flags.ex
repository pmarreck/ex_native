defmodule TreeFlags do
  use Supervisor
  @impl true
  def init(options) do
    Supervisor.init([%{id: :one, start: {Example, :start_link, []}}], options)
  end
end

defmodule DynamicFlags do
  use DynamicSupervisor
  @impl true
  def init(options), do: DynamicSupervisor.init(options)
end

defmodule Flags do
  def run do
    {:ok, {a, [child]}} = TreeFlags.init(strategy: :one_for_one)
    IO.inspect({a.strategy, a.intensity, a.period, a.auto_shutdown, child.id})
    {:ok, {b, []}} = Supervisor.init([], strategy: :rest_for_one, max_restarts: 6,
      max_seconds: 8, auto_shutdown: :any_significant)
    IO.inspect({b.strategy, b.intensity, b.period, b.auto_shutdown})
    {:ok, c} = DynamicFlags.init([])
    IO.inspect({c.strategy, c.intensity, c.period, c.max_children, c.extra_arguments})
    {:ok, d} = DynamicFlags.init(max_children: 4, extra_arguments: [:before],
      strategy: :custom, strategy: :other, max_restarts: 8, max_seconds: 10)
    IO.inspect({d.strategy, d.intensity, d.period, d.max_children, d.extra_arguments})
    try do
      Supervisor.init([], [])
      IO.puts("unexpected return")
    rescue
      e in ArgumentError -> IO.puts(e.message)
    end
  end
end
