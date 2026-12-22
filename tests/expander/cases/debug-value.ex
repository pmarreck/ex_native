defmodule DebugValueProbe do
  def add(value), do: dbg(value + 1)
  def show(value), do: Kernel.dbg(value, limit: 3)
  def variables(value) do
    next = value + 1
    dbg()
    {value, next}
  end
  def run do
    IO.inspect(dbg(IO.inspect(23)))
    dbg([1, 2, 3], print_location: false, limit: 2)
    dbg("é", syntax_colors: [])
    IO.inspect({add(1), show([1, 2, 3, 4]), variables(5)})
  end
end
