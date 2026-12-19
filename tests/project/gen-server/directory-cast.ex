defmodule CastDirectory do
  def send({pid, :working}, message) do
    IO.puts("send")
    :erlang.send(pid, message)
  end

  def send({_, :failed}, _), do: exit(:unknown)
end

defmodule CastServer do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}
  @impl true
  def handle_cast({:add, value}, n), do: {:noreply, n + value}
  @impl true
  def handle_call(:state, _, n), do: {:reply, n, n}
  @impl true
  def handle_info(_, _), do: {:noreply, -1}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, 10)
    dest = {:via, CastDirectory, {pid, :working}}
    IO.inspect(GenServer.cast(dest, {:add, 2}))
    IO.inspect(GenServer.call(pid, :state))
    IO.inspect(:gen_server.cast(dest, {:add, 30}))
    IO.inspect(GenServer.call(pid, :state))
    IO.inspect(GenServer.cast({:via, CastDirectory, {pid, :failed}}, {:add, 1}))
    IO.inspect(:gen_server.cast({:via, CastDirectory, {pid, :failed}}, {:add, 1}))
    IO.inspect(GenServer.call(pid, :state))
    :ok = GenServer.stop(pid)
  end
end
