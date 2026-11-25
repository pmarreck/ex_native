defmodule NativeSelective do
  def main do
    parent = self()
    send(parent, {:hold, "first"})
    send(parent, {:ordered, 17})
    send(parent, {:ordered, "earlier"})
    send(parent, {:ordered, "later"})
    send(parent, {:hold, "last"})

    IO.puts(
      receive do
        {:ordered, "later"} -> "first clause"
        {:ordered, value} when is_binary(value) -> value
      after
        0 -> "missed"
      end
    )

    for _ <- 1..4 do
      IO.puts(
        receive do
          {_, value} -> value
        after
          0 -> "missed"
        end
      )
    end

    IO.puts(
      receive do
        {:ordered, _} -> "unexpected"
      after
        0 -> "empty"
      end
    )

    send(parent, {:hold, "retained after timeout"})
    IO.puts(
      receive do
        {:absent, _} -> "unexpected"
      after
        (duration = trace(2)) -> "timer expired after #{duration}"
      end
    )

    send(parent, {:invalid, "matched with invalid timeout"})
    IO.puts(
      receive do
        {:invalid, value} -> value
      after
        trace(:bad) -> "unexpected"
      end
    )

    try do
      receive do
        {:absent, _} -> IO.puts("unexpected")
      after
        trace(:bad) -> IO.puts("unexpected")
      end
    rescue
      ErlangError -> IO.puts("invalid timeout after scan")
    end

    receive do
      {:hold, value} -> IO.puts(value)
    end

    payload = String.duplicate("α", 64)
    child = spawn(fn -> serve(parent, payload) end)
    receive do
      {:ready, ^child, value} -> IO.puts(byte_size(value))
    after
      3_000 -> raise "worker failed to start"
    end

    send(child, {:ping, parent, "reply from child"})
    receive do
      {:pong, ^child, body} -> IO.puts(body)
    after
      3_000 -> raise "worker failed to reply"
    end

    IO.puts("root finished")
  end

  defp trace(value) do
    IO.puts("timeout evaluated")
    value
  end

  defp serve(parent, payload) do
    send(parent, {:ready, self(), payload})

    receive do
      {:ping, sender, body} when is_pid(sender) ->
        send(sender, {:pong, self(), body})
    end

    receive do
    after
      :infinity -> :ok
    end
  end
end
