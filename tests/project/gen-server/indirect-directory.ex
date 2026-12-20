defmodule RouteBook do
  def whereis_name(RouteBook), do: self()
end

defmodule IndirectAddress do
  defp keep(name), do: name
  defp relay(addr), do: keep(addr)
  defp lookup(addr), do: GenServer.whereis(relay(addr)) == self()
  defp show(addr), do: IO.inspect(lookup(keep(addr)))
  def run do
    IO.inspect(keep({:via, RouteBook, RouteBook}))
    IO.inspect(lookup({:via, RouteBook, RouteBook}))
    show({:via, RouteBook, RouteBook})
    show(keep({:via, RouteBook, RouteBook}))
  end
end
