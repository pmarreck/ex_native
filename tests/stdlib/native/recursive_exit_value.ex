defmodule NativeRecursiveExitValue do
  def main do
    worker = spawn(&forward/0)
    reference = Process.monitor(worker)
    send(worker, :finish)

    receive do
      {:DOWN, ^reference, :process, ^worker, reason} ->
        IO.inspect(reason === {:wrapped, {:original, 42}})
        IO.inspect(reason)
    end
  end

  defp forward do
    receive do
      :finish ->
        leaf = spawn(&leaf/0)
        reference = Process.monitor(leaf)
        send(leaf, :finish)

        receive do
          {:DOWN, ^reference, :process, ^leaf, reason} ->
            :erlang.exit({:wrapped, reason})
        end
    end
  end

  defp leaf do
    receive do
      :finish -> :erlang.exit({:original, 42})
    end
  end
end
