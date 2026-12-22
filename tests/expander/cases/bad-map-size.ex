defmodule BadSize do
  def bad(value) do
    try do
      map_size(IO.inspect(value))
    rescue
      e in BadMapError -> {:badmap, e.term}
    end
  end
  def run do
    IO.inspect(bad(0))
    IO.inspect(bad(:missing))
    IO.inspect(map_size(%{ok: true}))
  end
end
