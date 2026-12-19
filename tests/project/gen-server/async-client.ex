defmodule AsyncClient do
  use GenServer
  @impl true
  def init(_), do: {:ok, :idle}
  @impl true
  def handle_call(:ping, _, state), do: {:reply, :pong, state}
  def handle_call(:hold, from, :idle), do: {:noreply, from}
  def handle_call(:release, _, from) do
    :gen_server.reply(from, :done)
    {:reply, :ok, :idle}
  end
  def handle_call(:crash, _, state), do: {:stop, :normal, state}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ok, name: :async_child)
    a = :gen_server.send_request(:async_child, :ping)
    IO.inspect(is_reference(a))
    IO.inspect(:gen_server.wait_response(a, :infinity))
    b = :gen_server.send_request(pid, :hold)
    :pong = GenServer.call(pid, :ping)
    IO.inspect(:gen_server.wait_response(b, 0))
    :ok = GenServer.call(pid, :release)
    IO.inspect(:gen_server.receive_response(b, :infinity))

    c = :gen_server.send_request(pid, :hold)
    :pong = GenServer.call(pid, :ping)
    IO.inspect(:gen_server.receive_response(c, 0))
    :ok = GenServer.call(pid, :release)
    IO.inspect(:gen_server.wait_response(c, 0))

    d = :gen_server.send_request(pid, :ping)
    IO.inspect(:gen_server.check_response(:other, d))
    receive do
      {[:alias | ^d], _} = msg -> IO.inspect(:gen_server.check_response(msg, d))
    end
    missing = :gen_server.send_request(:missing_server, :ping)
    IO.inspect(:gen_server.wait_response(missing, :infinity))
    stopped = :gen_server.send_request(pid, :crash)
    {:error, {:normal, ^pid}} = :gen_server.receive_response(stopped, :infinity)
    IO.puts("stopped")
    dead = :gen_server.send_request(pid, :ping)
    {:error, {:noproc, ^pid}} = :gen_server.wait_response(dead, :infinity)
    IO.puts("dead")
  end
end
