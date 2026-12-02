defmodule NativeGenServerRequests.Worker do
  @behaviour GenServer

  def init(total), do: {:ok, {:idle, total}}

  def handle_call(:state, _from, {:idle, total}), do: {:reply, total, {:idle, total}}

  def handle_call({:defer, observer}, from, {:idle, total}) do
    send(observer, :call_received)
    {:noreply, {:pending, total, from}}
  end

  def handle_cast({:add, increment}, {:idle, total}), do: {:noreply, {:idle, total + increment}}

  def handle_cast({:release, observer}, {:pending, total, from}) do
    :ok = GenServer.reply(from, :late_reply)
    send(observer, :late_reply_attempted)
    {:noreply, {:idle, total}}
  end
end

defmodule NativeGenServerRequests do
  alias NativeGenServerRequests.Worker

  def main do
    {:ok, server} = GenServer.start(Worker, 10, name: :exnative_genserver_requests)
    :ok = GenServer.cast(server, {:add, 2})
    IO.inspect(GenServer.call(:exnative_genserver_requests, :state))

    observer = self()
    try do
      GenServer.call(server, {:defer, observer}, 0)
    catch
      :exit, {:timeout, {GenServer, :call, [^server, {:defer, ^observer}, 0]}} ->
        IO.puts("caller timed out")
    end

    receive do :call_received -> :ok end
    :ok = GenServer.cast(server, {:release, observer})
    receive do :late_reply_attempted -> :ok end

    receive do
      _message -> IO.puts("unexpected message after call")
    after
      0 -> IO.puts("late reply discarded")
    end

    try do
      GenServer.call(observer, :state, 5000)
    catch
      :exit, {:calling_self, {GenServer, :call, [^observer, :state, 5000]}} ->
        IO.puts("self-call rejected")
    end

    try do
      GenServer.call(nil, :state, 5000)
    catch
      :exit, {:noproc, {GenServer, :call, [nil, :state, 5000]}} ->
        IO.puts("missing server reported")
    end

    IO.inspect(GenServer.call(server, :state))
    :ok = GenServer.stop(server)
    IO.inspect(Process.alive?(server))
  end
end
