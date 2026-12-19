defmodule RawServer do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}
  @impl true
  def handle_call(:get, _, n), do: {:reply, n, n}
  @impl true
  def handle_cast({:add, inc}, n), do: {:noreply, n + inc}
  @impl true
  def handle_info(_, _), do: {:noreply, -2}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, 37)
    send(pid, {:"$gen_cast", {:add, 5}})
    tag = make_ref()
    send(pid, {:"$gen_call", {self(), tag}, :get})
    # A synchronous stop from the same sender follows both raw requests.
    :ok = GenServer.stop(pid)
    receive do
      {^tag, result} -> IO.inspect({:raw, result})
    after
      0 -> IO.puts("missing reply")
    end
    explicit = make_ref()
    :ok = :gen_server.reply({self(), explicit}, :sent)
    receive do
      {^explicit, :sent} -> IO.puts("manual")
    after
      0 -> IO.puts("missing manual reply")
    end
  end

  def mixed do
    {:ok, pid} = GenServer.start(__MODULE__, 37)
    send(pid, {:"$gen_cast", {:add, 5}})
    :ok = GenServer.cast(pid, {:add, 7})
    IO.inspect(GenServer.call(pid, :get))
    :ok = GenServer.stop(pid)
  end
end
