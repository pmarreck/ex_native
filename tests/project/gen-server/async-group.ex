defmodule GroupClient do
  use GenServer
  @impl true
  def init(_), do: {:ok, :idle}
  @impl true
  def handle_call(:ping, _, state), do: {:reply, :pong, state}

  def run do
    empty = :gen_server.reqids_new()
    IO.inspect(:gen_server.wait_response(empty, 0, false))
    IO.inspect(:gen_server.receive_response(empty, :infinity, true))
    IO.inspect(:gen_server.check_response(:other, empty, false))
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    outside = :gen_server.send_request(pid, :ping)
    one = :gen_server.send_request(pid, :ping, :first, empty)
    two = :gen_server.send_request(pid, :ping, :second, one)
    IO.inspect(:gen_server.check_response(:other, two, true))
    {response, label, kept} = :gen_server.wait_response(two, :infinity, false)
    IO.inspect({response, label, kept == two})
    {next, key, left} = :gen_server.receive_response(kept, :infinity, true)
    IO.inspect({next, key, left == one})
    IO.inspect(:gen_server.wait_response(left, 0, false))
    IO.inspect(:gen_server.receive_response(outside, 0))
    missing = :gen_server.send_request(:absent, :ping, :failed, empty)
    {error, tag, rest} = :gen_server.wait_response(missing, :infinity, true)
    IO.inspect({error, tag, :gen_server.reqids_size(rest)})
    check = :gen_server.send_request(pid, :ping, :checked, empty)
    receive do
      {[:alias | _], _} = message ->
        {value, label, ids} = :gen_server.check_response(message, check, true)
        IO.inspect({value, label, :gen_server.reqids_size(ids)})
    end
    GenServer.stop(pid)
  end
end
