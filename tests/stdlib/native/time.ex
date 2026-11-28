# Erlang's time functions built natively, compared with BEAM's output (flake
# check stdlibNative): conversions between literal units and units known
# only at run time, rounded down as BEAM rounds, including 64-bit extremes
# and a result beyond them; invalid units, reported as BEAM reports them;
# and clock readings, checked for what is stable: integers that do not go
# backwards, in a plausible range. The monotonic clock's origin is
# unspecified, so its sign is not compared.
defmodule NativeStdlibTime do
  def convert(time, from, to), do: :erlang.convert_time_unit(time, from, to)
  def positive?(unit), do: :erlang.system_time(unit) > 0

  def main do
    for time <- [0, 1, -1, 7, -7, 1500, -1500, 999_999_999, -1_000_000_001, 9_223_372_036_854_775_807, -9_223_372_036_854_775_808] do
      IO.inspect({
        :erlang.convert_time_unit(time, :nanosecond, :second),
        :erlang.convert_time_unit(time, :millisecond, :second),
        :erlang.convert_time_unit(time, :native, :microsecond),
        :erlang.convert_time_unit(time, 3, 2),
        :erlang.convert_time_unit(time, :second, :millisecond),
        :erlang.convert_time_unit(time, 2, 3)
      })
    end

    IO.inspect(:erlang.convert_time_unit(1_180_591_620_717_411_303_424, :second, :nanosecond))

    for unit <- [:second, :millisecond, :microsecond, :nanosecond, :native, :perf_counter, :seconds, :bogus] do
      attempt(fn -> {convert(-1500, :millisecond, unit), convert(1_500_000_000, unit, :second), positive?(unit)} end)
    end

    for unit <- [1, 3, 1000, 0, -5] do
      attempt(fn -> {convert(-7, 2, unit), convert(7, unit, 3), positive?(unit)} end)
    end

    attempt(fn -> convert(1, :bogus, :fortnight) end)
    attempt(fn -> :erlang.monotonic_time(:bogus) end)
    attempt(fn -> :erlang.system_time(0) end)

    first = :erlang.monotonic_time()
    second = :erlang.monotonic_time()
    IO.inspect({is_integer(first), second >= first})
    IO.inspect(:erlang.monotonic_time(:millisecond) >= :erlang.convert_time_unit(first, :native, :millisecond))
    IO.inspect(:erlang.system_time(:second) > 1_700_000_000)
    IO.inspect(:erlang.system_time() > 1_700_000_000_000_000_000)
  end

  defp attempt(fun) do
    IO.inspect(fun.())
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
