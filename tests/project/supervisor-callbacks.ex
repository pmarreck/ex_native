defmodule Initialized do
  use Task
  def child_spec(arg) do
    IO.inspect({:child, arg})
    super(arg)
  end
end

defmodule ChildInit do
  def run do
    {:ok, {flags, [a, b]}} = Supervisor.init(
      [Initialized, {Initialized, IO.inspect(:argument)}],
      strategy: IO.inspect(:one_for_one)
    )
    IO.inspect({flags.strategy, a.id, b.id})
    IO.inspect({a.start, b.start})
    try do
      Supervisor.init([Initialized], strategy: nil)
      IO.puts("unexpected return")
    rescue
      e in ArgumentError -> IO.puts(e.message)
    end
  end
end

defmodule ChildA do
  use Agent
  def child_spec(arg) do
    IO.inspect({:called_a, arg})
    super(arg)
  end
end

defmodule ChildB do
  use Agent
  def child_spec(arg) do
    IO.inspect({:called_b, arg})
    super(arg)
  end
end

defmodule MixedInit do
  def run do
    {:ok, {_, [a, b, c]}} = Supervisor.init([
      {ChildA, IO.inspect(:first)},
      %{id: IO.inspect(:second), start: {Thing, :start, []}},
      {ChildB, IO.inspect(:third)}
    ], strategy: IO.inspect(:one_for_all))
    IO.inspect({a.id, b.id, c.id})
  end
end

defmodule InitChecks do
  def run do
    ChildInit.run()
    MixedInit.run()
    children = [ChildA, {ChildB, IO.inspect(:bound_argument)}]
    {:ok, {flags, [a, b]}} = Supervisor.init(children, strategy: IO.inspect(:one_for_one))
    IO.inspect({flags.strategy, a.id, b.id, a.start, b.start})
  end
end
