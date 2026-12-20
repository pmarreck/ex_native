defmodule HelperBook do
  def whereis_name(HelperBook), do: self()
end

defmodule ReturnedDirectory do
  defp provider, do: HelperBook
  defp address, do: {:via, provider(), HelperBook}
  defp keep(value), do: value
  def run do
    IO.inspect({:via, keep(HelperBook), HelperBook})
    IO.inspect(GenServer.whereis(address()) == self())
    IO.inspect(GenServer.whereis({:via, keep(HelperBook), HelperBook}) == self())
  end
end
