defmodule Plain do
  def no_spec, do: :ok
end

defmodule MissingSpec do
  def run do
    try do
      Supervisor.child_spec({Absent, IO.inspect(:first)}, id: IO.inspect(:second))
    rescue
      e in ArgumentError -> IO.puts(e.message)
    end
    try do
      Supervisor.child_spec(Plain, [])
    rescue
      e in ArgumentError -> IO.puts(e.message)
    end
  end
end

defmodule ForwardTask do
  use Task
end

defmodule DirectSpecs do
  def forward(module, data) do
    Supervisor.child_spec(module, id: data)
  end

  def run do
    module = ForwardTask
    a = Supervisor.child_spec(module, id: :saved)
    b = forward(ForwardTask, ForwardTask)
    IO.inspect({a.id, a.start})
    IO.inspect({b.id, b.start})
  end
end

defmodule ChildModules do
  def run do
    MissingSpec.run()
    DirectSpecs.run()
  end
end
