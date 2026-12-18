defmodule SysInvalid do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}

  def run do
    invalid(:bad)
    invalid(-1)
    invalid("not a timeout")
    try do
      :sys.suspend(:missing, -1)
    catch
      :error, :function_clause -> IO.puts("invalid suspend")
    end
    try do
      :sys.resume(:missing, :bad)
    catch
      :error, :function_clause -> IO.puts("invalid resume")
    end
    try do
      :sys.get_state(:missing, 4_294_967_296)
    catch
      :exit, {:noproc, {:sys, :get_state, [:missing, 4_294_967_296]}} -> IO.puts("absent")
    end
    {:ok, pid} = GenServer.start(__MODULE__, 19)
    try do
      :sys.suspend(pid, 4_294_967_296)
    catch
      :error, :timeout_value -> IO.puts("too large")
    end
    IO.inspect(:sys.get_state(pid))
    receive do
      {_, :ok} -> IO.puts("dispatched")
    after
      0 -> IO.puts("lost reply")
    end
    IO.inspect(:sys.resume(pid))
    IO.inspect(GenServer.stop(pid))
  end

  defp invalid(timeout) do
    try do
      :sys.get_state(self(), timeout)
    catch
      :error, :function_clause -> IO.puts("invalid read")
    end
  end
end
