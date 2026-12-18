defmodule Collision do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}

  def run do
    state = {:callback_failed, {:gen_server, :system_replace_state}, {:error, :original}}
    {:ok, pid} = GenServer.start_link(__MODULE__, state)
    IO.inspect(:sys.replace_state(pid, fn n -> n end))
    try do
      :sys.replace_state(pid, fn n ->
        if n == state, do: :erlang.error(:changed), else: n
      end)
    catch
      :error, {:callback_failed, {:gen_server, :system_replace_state}, {:error, reason}} -> IO.inspect(reason)
    end
    IO.inspect(:sys.get_state(pid) == state)
    :ok = GenServer.stop(pid)
  end
end
