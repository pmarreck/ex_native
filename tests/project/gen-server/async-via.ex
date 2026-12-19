defmodule AsyncDirectory do
  def whereis_name({pid, :found}), do: pid
  def whereis_name({_, :absent}), do: :undefined
  def whereis_name({_, :offline}), do: exit(:offline)
end

defmodule AsyncVia do
  use GenServer
  @impl true
  def init(_), do: {:ok, :idle}
  @impl true
  def handle_call(:ping, _, state), do: {:reply, :pong, state}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    name = {:via, AsyncDirectory, {pid, :found}}
    id = :gen_server.send_request(name, :ping)
    IO.inspect(:gen_server.wait_response(id, :infinity))
    missing = {:via, AsyncDirectory, {pid, :absent}}
    query = :gen_server.send_request(missing, :ping)
    {:error, {:noproc, ^missing}} = :gen_server.wait_response(query, :infinity)
    IO.puts("absent")
    offline = {:via, AsyncDirectory, {pid, :offline}}
    pending = :gen_server.send_request(offline, :ping, :label, :gen_server.reqids_new())
    {{:error, {:offline, ^offline}}, :label, rest} = :gen_server.receive_response(pending, :infinity, true)
    IO.inspect(:gen_server.reqids_size(rest))
    :ok = GenServer.stop(pid)
    dead = :gen_server.send_request({:via, AsyncDirectory, {pid, :found}}, :ping)
    {:error, {:noproc, ^pid}} = :gen_server.wait_response(dead, :infinity)
    IO.puts("dead")
    IO.inspect(AsyncDirectory == :"Elixir.AsyncDirectory")
  end
end
