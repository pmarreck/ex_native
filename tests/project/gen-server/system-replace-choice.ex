defmodule CallbackChoice do
  use GenServer
  @impl GenServer
  def init(n), do: {:ok, n}

  defp apply_choice(pid, kind, delta) do
    fun = case kind do
      :good -> fn n -> n + delta end
      :bad -> fn -> delta end
      _ -> :missing
    end
    try do
      IO.inspect(:sys.replace_state(pid, fun))
    catch
      :error, {:callback_failed, _, {:error, {:badarity, {f, [state]}}}} ->
        IO.inspect({f.(), state})
      :error, {:callback_failed, _, {:error, {:badfun, atom}}} ->
        IO.inspect(atom)
    end
  end

  def run do
    {:ok, pid} = GenServer.start_link(__MODULE__, 40)
    apply_choice(pid, :good, 2)
    apply_choice(pid, :bad, 10)
    apply_choice(pid, :other, 5)
    IO.inspect(:sys.get_state(pid))
    :ok = GenServer.stop(pid)
    try do
      :sys.replace_state(:absent, :missing)
    catch
      :exit, {:noproc, {:sys, {:replace_state, :missing}, [:absent]}} ->
        IO.puts("absent")
    end
  end
end
