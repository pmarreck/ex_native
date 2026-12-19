defmodule Example do
  use Task
end

defmodule BoundSpecs do
  def forward(data, mod) do
    Supervisor.child_spec({mod, data}, id: data)
  end
  def run do
    saved = {Example, IO.inspect(:once)}
    pair = saved
    a = Supervisor.child_spec(pair, id: Example)
    b = forward(Example, Example)
    IO.inspect({a.id, a.start, saved == pair})
    IO.inspect({b.id, b.start})
  end
end
