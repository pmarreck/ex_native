defmodule DeferredStack do
  use GenServer
  @impl true
  def init(_), do: {:ok, :empty}
  @impl true
  def handle_call({:hold, item}, from, state), do: {:noreply, {:waiting, from, item, state}}
  def handle_call(:pop, _, {:waiting, from, item, previous}) do
    GenServer.reply(from, {:done, item})
    {:reply, :ok, previous}
  end
  def handle_call(:pop, _, :empty), do: {:reply, :empty, :empty}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    first = :gen_server.send_request(pid, {:hold, 10})
    second = :gen_server.send_request(pid, {:hold, 20})
    third = :gen_server.send_request(pid, {:hold, 30})
    :ok = GenServer.call(pid, :pop)
    IO.inspect(:gen_server.receive_response(third, :infinity))
    IO.inspect(:gen_server.wait_response(first, 0))
    :ok = GenServer.call(pid, :pop)
    IO.inspect(:gen_server.receive_response(second, :infinity))
    :ok = GenServer.call(pid, :pop)
    IO.inspect(:gen_server.receive_response(first, :infinity))
    IO.inspect(GenServer.call(pid, :pop))
    GenServer.stop(pid)
  end
end
