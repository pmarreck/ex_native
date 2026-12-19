defmodule NoCallback do
  def ok, do: true
end

defmodule Callback do
  use Task
end

defmodule ForwardChild do
  def build(module, value) do
    Supervisor.child_spec({module, value}, id: :override)
  end
  def run do
    try do
      build(NoCallback, IO.inspect(:present))
    rescue
      e in ArgumentError -> IO.puts(e.message)
    end
    try do
      build(UnknownCallback, IO.inspect(:missing))
    rescue
      e in ArgumentError -> IO.puts(e.message)
    end
    c = build(Callback, 11)
    IO.inspect({c.id, c.start})
  end
end
