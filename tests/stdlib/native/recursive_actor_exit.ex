defmodule NativeRecursiveExitChain do
  def main do
    outer = spawn(&outer/0)
    reference = Process.monitor(outer)
    send(outer, :finish)

    receive do
      {:DOWN, ^reference, :process, ^outer, {:outer, {:inner, {:leaf, 42}}}} ->
        IO.puts("received both wrappers and the original reason")

      {:DOWN, ^reference, :process, ^outer, _} ->
        IO.puts("received an unexpected exit reason")
    end
  end

  defp outer do
    receive do
      :finish -> wrap_exit(spawn(&inner/0), :outer)
    end
  end

  defp inner do
    receive do
      :finish -> wrap_exit(spawn(&leaf/0), :inner)
    end
  end

  defp leaf do
    receive do
      :finish -> :erlang.exit({:leaf, 42})
    end
  end

  defp wrap_exit(worker, tag) do
    reference = Process.monitor(worker)
    send(worker, :finish)

    receive do
      {:DOWN, ^reference, :process, ^worker, reason} -> :erlang.exit({tag, reason})
    end
  end
end
