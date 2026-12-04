defmodule NativeCalendarFixedUnitsContract do
  def main do
    for {day, amount, unit} <- [
          {{5, {1, 2}}, 1, :second},
          {{5, {1, 2}}, -86_401, :second},
          {{-1, {11, 12}}, 500, :millisecond},
          {{0, {0, 86_400_000_000}}, -1, :nanosecond},
          {{0, {0, 86_400_000_000}}, 1, :nanosecond},
          {{7, {3, 7}}, 1, 3},
          {{-3, {1, 3}}, -10, 1_000_003},
          {{0, {0, 1}}, 9_223_372_036_854_775_807, :second}
        ] do
      IO.inspect(Calendar.ISO.shift_time_unit(day, amount, unit))
    end

    clock = {0, 0, 0, {0, 2}}
    IO.inspect(Calendar.ISO.shift_time_unit(clock, -1, :nanosecond))
    IO.inspect(Calendar.ISO.shift_time_unit(clock, {0, 6}, :microsecond))
    IO.inspect(Calendar.ISO.shift_time_unit(clock, {1, 6}, :microsecond))
    IO.inspect(Calendar.ISO.shift_time_unit(clock, -86_400_000, :millisecond))
    IO.inspect(Calendar.ISO.shift_time_unit({23, 59, 59, {999_000, 3}}, 1, :millisecond))
    IO.inspect(Calendar.ISO.shift_time_unit({23, 59, 59, {0, 0}}, 4, 3))

    midnight = {2024, 3, 1, 0, 0, 0, {0, 1}}
    IO.inspect(Calendar.ISO.shift_time_unit(midnight, -1, :nanosecond))
    IO.inspect(Calendar.ISO.shift_time_unit(midnight, {0, 5}, :microsecond))
    IO.inspect(Calendar.ISO.shift_time_unit(midnight, {1, 5}, :microsecond))
    IO.inspect(Calendar.ISO.shift_time_unit({-400, 2, 29, 23, 59, 59, {0, 0}}, 1, :second))
    IO.inspect(Calendar.ISO.shift_time_unit({-1, 12, 31, 23, 59, 59, {999_999, 6}}, 1, :microsecond))

    for unit <- [:second, :millisecond, :microsecond, :nanosecond, 1, 0, -10, 1_000_003] do
      IO.inspect({unit, Calendar.ISO.time_unit_to_precision(unit)})
    end

    for unit <- [:native, :minute, "second"] do
      try do
        Calendar.ISO.shift_time_unit(clock, 1, unit)
      rescue
        FunctionClauseError -> IO.puts("unsupported shift unit")
      end

      try do
        Calendar.ISO.time_unit_to_precision(unit)
      rescue
        FunctionClauseError -> IO.puts("unsupported precision unit")
      end
    end

    for unit <- [0, -1] do
      try do
        Calendar.ISO.shift_time_unit({0, {0, 1}}, 1, unit)
      rescue
        caught in ArgumentError -> IO.puts(caught.message)
      end
    end

    IO.puts("completed")
  end
end
