defmodule ExNativeBenchmarkMailbox do
  def main do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    parent = self()
    worker = spawn_link(fn -> echo(parent) end)
    IO.puts("ready")
    IO.puts(exchange(worker, warmup, 0))
    IO.puts(exchange(worker, rounds, 0))
    send(worker, :stop)
  end

  defp echo(parent) do
    receive do
      {:ping, value} ->
        send(parent, {:pong, value + value})
        echo(parent)

      :stop ->
        :ok
    end
  end

  defp exchange(_, 0, checksum), do: checksum

  defp exchange(worker, rounds, checksum) do
    send(worker, {:ping, rounds})

    receive do
      {:pong, reply} -> exchange(worker, rounds - 1, checksum + reply)
    end
  end
end
