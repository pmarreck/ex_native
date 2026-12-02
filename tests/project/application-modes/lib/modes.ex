defmodule ExNativeApplicationModes.Boot do
  @behaviour Application
  def start(:normal, []) do
    observer = Application.fetch_env!(:exnative_application_modes, :observer)
    case Application.get_env(:exnative_application_modes, :startup, :run) do
      :refuse -> {:error, :refused}
      :return_normal -> {:error, :normal}
      :exit_normal -> exit(:normal)
      :run ->
        pid = spawn_link(fn ->
          receive do
            {:finish, reason} -> exit(reason)
          end
        end)
        send(observer, {:application_root, pid})
        {:ok, pid}
    end
  end
  def stop(_state), do: :ok
end

defmodule ExNativeApplicationModes do
  def main, do: run(fn _reason -> :ok end)

  def run(wait_for_controller) do
    [mode, input] = System.argv()
    :ok = Application.put_env(:exnative_application_modes, :observer, self())
    # A fatal application exit still ends the program when the entry traps exits.
    Process.flag(:trap_exit, true)
    case input do
      failure when failure in ["refuse", "return_normal", "exit_normal"] ->
        startup = case failure do
          "refuse" -> :refuse
          "return_normal" -> :return_normal
          "exit_normal" -> :exit_normal
        end
        :ok = Application.put_env(:exnative_application_modes, :startup, startup)
        IO.puts("starting a failing application")
        case {mode, startup} do
          {"temporary", _} -> survive_start_failure(mode, startup)
          {"transient", :exit_normal} -> survive_start_failure(mode, startup)
          _ ->
            _ = start(mode)
            receive do :unexpected_survival -> IO.puts("unexpected survival") end
        end
      _ ->
        root = boot(mode)
        # A repeated ensure keeps the policy from the first start.
        {:ok, []} = Application.ensure_all_started(:exnative_application_modes, :permanent)
        reason = case input do
          "normal" -> :normal
          "shutdown" -> :shutdown
          "abnormal" -> :abnormal
          "tuple_shutdown" -> {:shutdown, :detail}
        end
        monitor = Process.monitor(root)
        IO.puts("stopping the application root")
        send(root, {:finish, reason})
        case {mode, input} do
          {"temporary", _} -> recover(root, monitor, reason, mode, wait_for_controller)
          {"transient", "normal"} -> recover(root, monitor, reason, mode, wait_for_controller)
          _ -> receive do :unexpected_survival -> IO.puts("unexpected survival") end
        end
    end
  end

  defp survive_start_failure(mode, startup) do
    failure = case startup do
      :refuse -> :refused
      :return_normal -> :normal
      :exit_normal -> {:EXIT, :normal}
    end
    {:error, {:exnative_application_modes, {^failure, {ExNativeApplicationModes.Boot, :start, [:normal, []]}}}} = start(mode)
    IO.puts("caller survived failed startup")
  end

  defp start(mode) do
    case mode do
      "temporary" -> Application.ensure_all_started(:exnative_application_modes, :temporary)
      "transient" -> Application.ensure_all_started(:exnative_application_modes, :transient)
      "permanent" -> Application.ensure_all_started(:exnative_application_modes, :permanent)
    end
  end

  defp boot(mode) do
    {:ok, [:exnative_application_modes]} = start(mode)
    receive do
      {:application_root, pid} when is_pid(pid) -> pid
    end
  end

  defp recover(root, monitor, reason, mode, wait_for_controller) do
    receive do
      {:DOWN, ^monitor, :process, ^root, ^reason} -> IO.puts("monitor kept root reason")
    end
    wait_for_controller.(reason)
    replacement = boot(mode)
    IO.inspect(replacement != root)
    {:ok, []} = Application.ensure_all_started(:exnative_application_modes)
    IO.puts("application started again")
  end
end
