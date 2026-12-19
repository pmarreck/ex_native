defmodule MixedReply do
  use GenServer
  @impl true
  def init(_), do: {:ok, :idle}
  @impl true
  def handle_call(:hold, from, :idle), do: {:noreply, {:pending, from}}
  def handle_call(:release, _, {:pending, from}) do
    GenServer.reply(from, :ready)
    {:reply, :ok, :idle}
  end
  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    tag = make_ref()
    send(pid, {:"$gen_call", {self(), tag}, :hold})
    :ok = GenServer.call(pid, :release)
    receive do
      {^tag, :ready} -> IO.puts("ordinary")
    end
    ref = Process.monitor(pid, alias: :demonitor)
    send(pid, {:"$gen_call", {self(), [:alias | ref]}, :hold})
    :ok = GenServer.call(pid, :release)
    receive do
      {[:alias | ^ref], :ready} -> IO.puts("alias")
    end
    Process.demonitor(ref, [:flush])
    :ok = GenServer.stop(pid)
  end
end
