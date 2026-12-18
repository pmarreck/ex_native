defmodule InvalidStateFun do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}

  def run do
    {:ok, pid} = GenServer.start_link(__MODULE__, 123)
    try do
      :sys.replace_state(pid, fn -> :wrong end)
    catch
      :error, {:callback_failed, {:gen_server, :system_replace_state}, {:error, {:badarity, {fun, [state]}}}} ->
        IO.inspect({is_function(fun, 0), state})
    end
    try do
      :sys.replace_state(pid, :nope)
    catch
      :error, {:callback_failed, {:gen_server, :system_replace_state}, {:error, {:badfun, value}}} ->
        IO.inspect(value)
    end
    IO.inspect(:sys.get_state(pid))
    :ok = GenServer.stop(pid)
  end
end
