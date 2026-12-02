defmodule NativeGenServerService.Worker do
  @behaviour GenServer

  def init(total), do: {:ok, total}
  def handle_call(:state, _from, total), do: {:reply, total, total}
  def handle_cast({:add, increment}, total), do: {:noreply, total + increment}
  def handle_cast(:fail, _total), do: exit(:test_job_failure)
end

defmodule NativeGenServerService do
  alias NativeGenServerService.Worker

  def main do
    {:ok, server} = GenServer.start(Worker, 10, name: :native_service)
    IO.inspect(GenServer.call(server, :state))
    :ok = GenServer.cast(server, {:add, 2})
    IO.inspect(GenServer.call(:native_service, :state, :infinity))

    observer = self()
    try do
      GenServer.call(observer, :state, 5000)
    catch
      :exit, {:calling_self, {GenServer, :call, [^observer, :state, 5000]}} ->
        IO.puts("self-call rejected")
    end
    try do
      GenServer.call(nil, :state)
    catch
      :exit, {:noproc, {GenServer, :call, [nil, :state, 5000]}} ->
        IO.puts("missing server reported")
    end
    :ok = GenServer.cast(:nothing_registered, {:add, 1})

    reference = Process.monitor(server)
    :ok = GenServer.cast(server, :fail)
    receive do
      {:DOWN, ^reference, :process, ^server, :test_job_failure} ->
        IO.puts("server crashed")
    end
    IO.inspect(Process.alive?(server))
  end
end
