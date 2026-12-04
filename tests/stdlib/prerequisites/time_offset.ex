defmodule NativeTimeOffsetContract do
  def main do
    first_monotonic = :erlang.monotonic_time()
    first_offset = :erlang.time_offset()
    system = :erlang.system_time()
    last_offset = :erlang.time_offset()
    last_monotonic = :erlang.monotonic_time()

    IO.inspect({is_integer(first_offset), first_monotonic <= last_monotonic})
    IO.inspect({
      first_monotonic + min(first_offset, last_offset) <= system,
      system <= last_monotonic + max(first_offset, last_offset)
    })

    for unit <- [:second, :millisecond, :microsecond, :nanosecond, :native] do
      before = :erlang.time_offset()
      raw = :erlang.time_offset(unit)
      public = System.time_offset(unit)
      after_read = :erlang.time_offset()
      lower = :erlang.convert_time_unit(min(before, after_read), :native, unit)
      upper = :erlang.convert_time_unit(max(before, after_read), :native, unit)
      IO.inspect({unit, lower <= raw, raw <= upper, lower <= public, public <= upper})
    end

    IO.inspect({is_integer(System.time_offset()), is_integer(System.time_offset(37))})
    IO.inspect(raw_unit_error(:invalid_unit))
    IO.inspect(system_unit_error("invalid type"))
    IO.puts("completed")
  end

  defp raw_unit_error(unit) do
    :erlang.time_offset(unit)
    "unexpected raw time offset success"
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp system_unit_error(unit) do
    System.time_offset(unit)
    "unexpected System time offset success"
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
