# A call to the running server itself exits before enqueueing. A cast
# joins the same mailbox as send/2 and sees the next callback state.
# Only the final external read may print a dispatch marker. This also
# catches a self-call that exits but still queues the request.
# Check both APIs and both pid and local name destinations. With the
# callbacks in FIFO order, the state changes from 1 to 11, 12 and 24.
(
cd config-mailbox
cat >self.ex <<'EX'
defmodule SelfRequests do
  use GenServer

  defp request do
    IO.puts("request evaluated")
    :read
  end

  defp timeout do
    IO.puts("timeout evaluated")
    0
  end

  def main do
    {:ok, pid} = GenServer.start(__MODULE__, self(), name: :self_requests)
    IO.inspect(GenServer.call(pid, :begin))
    receive do
      {:done, value} -> IO.inspect(value)
    end
    IO.inspect(GenServer.call(pid, :read))
    GenServer.stop(pid)
  end

  @impl true
  def init(owner), do: {:ok, {owner, 1}}

  @impl true
  def handle_call(:read, _from, {_, n} = state) do
    IO.puts("read dispatched")
    {:reply, n, state}
  end

  def handle_call(:begin, _from, {owner, n}) do
    pid = self()
    try do
      GenServer.call(pid, request(), :infinity)
    catch
      :exit, {:calling_self, {GenServer, :call, [^pid, :read, :infinity]}} ->
        IO.puts("pid self-call")
    end
    try do
      :gen_server.call(:self_requests, request(), timeout())
    catch
      :exit, {:calling_self, {:gen_server, :call, [:self_requests, :read, 0]}} ->
        IO.puts("named self-call")
    end
    :ok = GenServer.cast(self(), :increment)
    send(self(), :double)
    :ok = :gen_server.cast(:self_requests, :finish)
    {:reply, n, {owner, n + 10}}
  end

  @impl true
  def handle_cast(:increment, {owner, n}), do: {:noreply, {owner, n + 1}}
  def handle_cast(:finish, {owner, n}) do
    send(owner, {:done, n})
    {:noreply, {owner, n}}
  end

  @impl true
  def handle_info(:double, {owner, n}), do: {:noreply, {owner, n * 2}}
end
EX
cat >expected <<'TEXT'
request evaluated
pid self-call
request evaluated
timeout evaluated
named self-call
1
24
read dispatched
24
TEXT
exn emit-rust self.ex --actor --entry SelfRequests.main/0 --out-dir self-out
build_independent_program self-out
for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" self-out/target/debug/exnative-application >actual 2>stderr
    test ! -s stderr
    diff -u expected actual
done
)
