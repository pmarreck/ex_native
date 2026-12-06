defmodule NativeApplicationStop.App do
  def start(:normal, []) do
    {:ok, root} = Supervisor.start_link([], strategy: :one_for_one)
    true = Process.register(root, NativeApplicationStop.Root)
    {:ok, root}
  end
end

defmodule NativeApplicationStop do
  def main do
    IO.inspect(Application.stop(:native_application_stop))
    IO.inspect(:application.stop(:unknown_native_application))
    first = cycle(false)
    second = cycle(true)
    IO.inspect(first !== second)
    IO.inspect(Application.stop(:native_application_stop))
    IO.inspect(Application.get_env(:native_application_stop, :kept))
    IO.puts("completed")
  end

  def unknown, do: IO.inspect(Application.stop(:unknown_native_application))

  defp cycle(raw) do
    IO.inspect(Application.ensure_all_started(:native_application_stop, :permanent))
    case Process.whereis(NativeApplicationStop.Root) do
      root when is_pid(root) -> stop_root(root, raw)
      nil -> :erlang.error(:missing_supervisor)
    end
  end

  defp stop_root(root, raw) do
    reference = Process.monitor(root)

    result =
      case raw do
        true -> :application.stop(:native_application_stop)
        false -> Application.stop(:native_application_stop)
      end

    IO.inspect(result)
    IO.inspect(Process.alive?(root))
    IO.inspect(Process.whereis(NativeApplicationStop.Root))

    receive do
      {:DOWN, ^reference, :process, ^root, reason} -> IO.inspect(reason)
    end

    root
  end
end
