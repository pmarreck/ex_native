defmodule FaultDirectory do
  def whereis_name(:exit), do: exit(:unavailable)
  def whereis_name(:invalid), do: :unknown
  def whereis_name(:raise), do: raise(ArgumentError, "bad")
  def whereis_name(:self), do: self()
end
defmodule DirectoryErrors do
  def run do
    name = {:via, FaultDirectory, :exit}
    try do
      GenServer.call(name, :get)
    catch
      :exit, :unavailable -> IO.puts("lookup exit")
      :exit, _ -> IO.puts("wrong elixir")
    end
    try do
      :gen_server.call(name, :get)
    catch
      :exit, {:unavailable, {:gen_server, :call, [^name, :get]}} -> IO.puts("wrapped exit")
      :exit, _ -> IO.puts("wrong erlang")
    end
    try do
      :gen_server.call({:via, FaultDirectory, :raise}, :get)
    catch
      :exit, {{%ArgumentError{}, [{FaultDirectory, :whereis_name, 1, _} | _]}, {:gen_server, :call, _}} -> IO.puts("wrapped error")
      :exit, _ -> IO.puts("wrong error")
    end
    try do
      :gen_server.call({:via, FaultDirectory, :self}, :get, 1000)
    catch
      :exit, {:calling_self, {:gen_server, :call, [{:via, FaultDirectory, :self}, :get, 1000]}} ->
        IO.puts("self")
      :exit, _ -> IO.puts("wrong self")
    end
  end
end
