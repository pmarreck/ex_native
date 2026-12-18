defmodule RaiseWorker do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}
end

defmodule FailClient do
  def run do
    {:ok, pid} = GenServer.start_link(RaiseWorker, 10)
    :ok = :sys.suspend(pid)
    try do
      :sys.replace_state(pid, fn n -> throw({:oops, n}) end)
    catch
      :error, {:callback_failed, {:gen_server, :system_replace_state}, {:throw, reason}} -> IO.inspect(reason)
    end
    try do
      :sys.replace_state(pid, fn _ -> exit(:gone) end)
    catch
      :error, {:callback_failed, {:gen_server, :system_replace_state}, {:exit, reason}} -> IO.inspect(reason)
    end
    try do
      :sys.replace_state(pid, fn _ -> :erlang.error(:oops) end)
    catch
      :error, {:callback_failed, {:gen_server, :system_replace_state}, {:error, reason}} -> IO.inspect(reason)
    end
    IO.inspect(:sys.get_state(pid))
    :ok = :sys.resume(pid)
    :ok = GenServer.stop(pid)
  end
end
