defmodule BlockedInit do
  use GenServer
  @impl GenServer
  def init(:blocked) do
    Process.flag(:trap_exit, true)
    receive do
      :release -> {:ok, :released}
    end
  end
  def init(:ready), do: {:ok, :ready}

  defp option(key, value) do
    IO.inspect(key)
    value
  end

  def run do
    Process.flag(:trap_exit, true)
    IO.inspect(:gen_server.start(__MODULE__, :blocked, [timeout: 10]))
    IO.inspect(:gen_server.start_link({:local, :waiting}, __MODULE__, :blocked, [timeout: 0]))
    IO.inspect(:erlang.whereis(:waiting))
    IO.inspect(GenServer.start_link(__MODULE__, :blocked,
      timeout: option(:timeout, 10), name: option(:name, :waiting)))
    IO.inspect(:erlang.whereis(:waiting))
    receive do
      {:EXIT, _, _} -> IO.puts("unexpected exit")
    after
      0 -> IO.puts("no exit")
    end
    {:ok, pid} = GenServer.start(__MODULE__, :ready,
      name: option(:name, :waiting), timeout: option(:timeout, :infinity))
    IO.inspect(Process.whereis(:waiting) == pid)
    IO.inspect(GenServer.start_link(__MODULE__, :blocked, name: :waiting, timeout: 0) ==
      {:error, {:already_started, pid}})
    IO.inspect(:gen_server.start({:local, :waiting}, __MODULE__, :blocked, [timeout: :bad]) ==
      {:error, {:already_started, pid}})
    IO.inspect(GenServer.stop(pid))
    invalid(:bad)
    invalid(-1)
    invalid(4_294_967_296)
  end

  defp invalid(timeout) do
    try do
      GenServer.start(__MODULE__, :ready, timeout: timeout)
      IO.puts("unexpected success")
    catch
      :error, :timeout_value -> IO.puts("invalid timeout")
    end
  end
end
