defmodule RelativeTimers do
  defp start(delay) do
    try do
      ref = :erlang.start_timer(delay, self(), :pending)
      IO.inspect(is_integer(:erlang.cancel_timer(ref)))
    catch
      :error, :badarg -> IO.puts("timer range")
      :error, _ -> IO.puts("wrong error")
    end
  end

  defp send_later(delay) do
    try do
      ref = :erlang.send_after(delay, self(), :pending)
      IO.inspect(is_integer(:erlang.cancel_timer(ref)))
    catch
      :error, :badarg -> IO.puts("timer range")
      :error, _ -> IO.puts("wrong error")
    end
  end

  def run do
    start(9_000_000_000_000)
    send_later(9_000_000_000_000)
    start(9_223_372_035_001)
    send_later(9_223_372_036_854)
  end
end
