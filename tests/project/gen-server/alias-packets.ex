defmodule AliasPackets do
  use GenServer
  @impl true
  def init(_), do: {:ok, :ready}
  @impl true
  def handle_call(:echo, {_pid, [:alias | ref]}, state), do: {:reply, is_reference(ref), state}
  def handle_call(:manual, from, state) do
    GenServer.reply(from, :sent)
    {:noreply, state}
  end
  def handle_call(:last, _from, state), do: {:stop, :normal, :last_reply, state}
  def handle_call(:direct, _from, state), do: {:reply, :direct_reply, state}

  def run do
    {:ok, pid} = GenServer.start(__MODULE__, :ok)
    IO.inspect(GenServer.call(pid, :direct))
    IO.inspect(ask(pid, :echo))
    IO.inspect(ask(pid, :manual))
    revoked = Process.monitor(pid, alias: :demonitor)
    Process.demonitor(revoked, [:flush])
    send(pid, {:"$gen_call", {self(), [:alias | revoked]}, :echo})
    IO.inspect(ask(pid, :last))
    receive do
      {[:alias | ^revoked], _} -> IO.puts("leaked")
      {:DOWN, _, _, _, _} -> IO.puts("unexpected down")
    after
      0 -> IO.puts("clean")
    end
  end

  defp ask(pid, request) do
    ref = Process.monitor(pid, alias: :demonitor)
    send(pid, {:"$gen_call", {self(), [:alias | ref]}, request})
    receive do
      {[:alias | ^ref], response} ->
        Process.demonitor(ref, [:flush])
        response
      {:DOWN, ^ref, _, _, _} -> :down
    end
  end
end
