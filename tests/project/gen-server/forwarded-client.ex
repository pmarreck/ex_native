defmodule DirectoryClient do
  def whereis_name(key), do: :global.whereis_name(key)
  def register_name(key, pid), do: :global.register_name(key, pid)
  def unregister_name(key), do: :global.unregister_name(key)
  def send(key, message), do: :global.send(key, message)
end

defmodule ForwardClient do
  use GenServer
  def init(n), do: {:ok, n}
  def handle_call(:read, _, n), do: {:reply, n, n}
  def handle_cast(:step, n), do: {:noreply, n + 1}

  defp request(name) do
    IO.inspect(is_pid(GenServer.whereis(name)))
    GenServer.cast(name, :step)
    IO.inspect(:gen_server.call(name, :read))
    :gen_server.cast(name, :step)
    IO.inspect(GenServer.call(name, :read, 5000))
    id = :gen_server.send_request(name, :read)
    IO.inspect(:gen_server.receive_response(id, :infinity))
    IO.inspect(:gen_server.stop(name))
    IO.inspect(GenServer.whereis(name))
  end

  def run do
    named = {:via, DirectoryClient, :count}
    {:ok, _} = GenServer.start_link(__MODULE__, 10, name: named)
    request(named)
  end
end
