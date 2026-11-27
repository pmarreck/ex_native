defmodule NativeListTransfer do
  # Lists that are built in one actor, shared by prepending, sent to others and
  # released on whichever thread finishes last. The sizes exceed any bounded
  # per-thread stock of recycled list cells.
  def main do
    shared = Enum.map(1..40_000, &(&1 * 3))
    parent = self()

    for id <- 1..8 do
      spawn(fn -> work(parent, id) end)
    end

    IO.puts(collect(8, 0, 0))

    pids = for id <- 1..4, do: spawn(fn -> echo(parent, id) end)
    for pid <- pids, do: send(pid, {:list, [0 | shared]})
    IO.puts(gather(4, 0))
    IO.puts(length(shared))
    IO.puts(Enum.reduce(shared, 0, &(&1 + &2)))
  end

  defp work(parent, id) do
    list = Enum.map(1..30_000, &(&1 + id))
    longer = [id | list]
    send(parent, {:done, id, Enum.reduce(longer, 0, &(&1 + &2)), length(longer)})
  end

  defp collect(0, sum, count), do: sum + count

  defp collect(left, sum, count) do
    receive do
      {:done, id, total, length} -> collect(left - 1, sum + total + id, count + length)
    end
  end

  defp echo(parent, id) do
    receive do
      {:list, list} -> send(parent, {:echo, id, list, length(list)})
    end
  end

  defp gather(0, sum), do: sum

  defp gather(left, sum) do
    receive do
      {:echo, id, list, length} -> gather(left - 1, sum + id + length + hd(tl(list)))
    end
  end
end
