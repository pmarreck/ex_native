defmodule UnavailableDirectory do
  def whereis_name(_), do: exit(:unavailable)
  def register_name(_, _), do: :yes
  def unregister_name(_), do: :ok
end

defmodule InactiveService do
  use GenServer
  @impl true
  def init(x), do: {:ok, x}
  def run do
    try do
      GenServer.start(__MODULE__, 0, name: {:via, UnavailableDirectory, :key})
    catch
      :exit, :unavailable -> IO.puts("unavailable")
      :exit, _ -> IO.puts("wrong reason")
    end
  end
end
