defmodule NativeRecursiveExitJoinContract do
  def main do
    IO.inspect(joined_exit(:preserve))
    IO.inspect(joined_exit(:replace))
  end

  defp joined_exit(mode) do
    worker = spawn(fn ->
      receive do
        :stop -> :erlang.exit(:worker_finished)
      end
    end)

    reference = Process.monitor(worker)
    send(worker, :stop)

    reason =
      receive do
        {:DOWN, ^reference, :process, ^worker, reason} -> reason
      end

    payload =
      case mode do
        :preserve -> reason
        :replace -> {:replacement, :ready}
      end

    :erlang.exit({:wrapped, payload})
  catch
    :exit, {:wrapped, received} -> received
  end
end
