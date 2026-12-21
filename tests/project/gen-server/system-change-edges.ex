defmodule UpgradeEdges do
  use GenServer
  @impl true
  def init(n), do: {:ok, n}

  @impl true
  def code_change(_, n, :thrown), do: throw({:ok, n + 1})
  def code_change(_, _, :exit), do: exit(:bad_version)
  def code_change(_, _, :malformed), do: :bad_reply
  def code_change(_, _, :fail), do: :erlang.error(:bad_upgrade)
  def code_change(_, n, :apply), do: {:ok, n + 10}

  def run do
    {:ok, pid} = :gen_server.start({:local, :upgrade_server}, __MODULE__, 5, [])
    :ok = :sys.suspend(pid)
    IO.inspect(:sys.change_code(:upgrade_server, WrongModule, 3, :apply))
    IO.inspect(:sys.change_code(pid, __MODULE__, 3, :thrown))
    IO.inspect(:sys.change_code(pid, __MODULE__, 3, :exit))
    IO.inspect(:sys.change_code(pid, __MODULE__, 3, :malformed))
    result = :sys.change_code(pid, __MODULE__, 3, :fail)
    case result do
      {:error, {:EXIT, {:bad_upgrade, [{mod, name, arity, _} | _]}}} ->
        IO.inspect({mod, name, arity})
      _ -> IO.inspect(:mismatch)
    end
    IO.inspect(:sys.get_state(pid))
    :ok = :sys.resume(pid)
    GenServer.stop(pid)
    try do
      :sys.change_code(:upgrade_server, __MODULE__, 3, :apply, 5000)
    catch
      :exit, reason -> IO.inspect(reason)
    end
  end
end
