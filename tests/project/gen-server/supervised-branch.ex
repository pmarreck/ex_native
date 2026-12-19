defmodule ConditionalStart do
  def child_spec(args) do
    IO.puts("spec")
    %{id: __MODULE__, start: {__MODULE__, :boot, [args]}}
  end

  def boot(%{a: a, b: b}) do
    IO.inspect({a, b})
    :ignore
  end

  def run do
    Process.flag(:trap_exit, true)
    start(false)
    start(true)
  end

  defp start(enabled) do
    children = [{ConditionalStart, %{b: IO.inspect(2), a: IO.inspect(1)}}]
    if enabled do
      case Supervisor.start_link(children, strategy: :one_for_one) do
        {:ok, pid} ->
          Process.exit(pid, :shutdown)
          receive do
            {:EXIT, ^pid, :shutdown} -> IO.puts("done")
          end
        _ -> IO.puts("failed")
      end
    else
      IO.puts("skipped")
    end
  end
end
