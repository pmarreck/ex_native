defmodule NativeMailboxLoop do
  def main do
    [iterations] = System.argv()
    count = String.to_integer(iterations)
    parent = self()
    worker = spawn(fn -> listen(parent) end)
    receive do :ready -> :ok end
    payload = [String.duplicate("actor payload ", 16), "end"]

    try do
      IO.puts(roundtrips(worker, count, 0, payload))
      send(worker, :stop)
      receive do :stopped -> :ok end
    after
      IO.puts("cleanup")
    end
  end

  defp listen(parent) do
    send(parent, :ready)
    serve(parent)
  end

  defp serve(parent) do
    receive do
      {:ping, ^parent, value, payload} ->
        send(parent, {:pong, self(), value, payload})
        serve(parent)

      :stop ->
        send(parent, :stopped)
        :ok
    end
  end

  defp roundtrips(_worker, 0, total, _payload), do: total

  defp roundtrips(worker, remaining, total, payload) do
    send(worker, {:ping, self(), remaining, payload})

    receive do
      {:pong, ^worker, value, ^payload} ->
        roundtrips(worker, remaining - 1, total + value, payload)
    end
  end
end
