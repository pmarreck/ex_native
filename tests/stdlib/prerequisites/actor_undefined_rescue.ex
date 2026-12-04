defmodule NativeActorUndefinedRescueContract do
  def main do
    parent = self()
    spawn(fn -> run(parent) end)

    receive do
      {:results, callback, raw} ->
        IO.inspect(callback)
        IO.inspect(raw)
        IO.puts("completed")
    end
  end

  defp run(parent), do: send(parent, {:results, missing_callback(), raw_undef()})

  defp missing_callback do
    time = %Time{calendar: Calendar.ISO, hour: 0, minute: 0, second: 0, microsecond: {0, 0}}
    Time.convert!(time, NativeMissingActorClock)
    :unexpected_return
  rescue
    caught in UndefinedFunctionError -> fields(caught)
  end

  defp raw_undef do
    fail()
  rescue
    caught in UndefinedFunctionError -> fields(caught)
  end

  defp fail, do: :erlang.error(:undef)

  defp fields(caught) do
    {caught.module, caught.function, caught.arity, caught.message, caught.reason, caught.__exception__}
  end
end
