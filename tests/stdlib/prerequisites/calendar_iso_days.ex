defmodule NativeCalendarISODaysContract do
  def main do
    IO.inspect(Calendar.ISO.day_rollover_relative_to_midnight_utc())

    for day <- [-146_098, -146_097, -366, -365, -1, 0, 1, 59, 60, 365, 366,
                 719_528, 730_484, 730_485, 876_581, 876_582],
        fraction <- [{0, 0}, {1, 2}, {13, 24}, {1, 7}, {86_399_999_999, 86_400_000_000}] do
      round_trip(day, fraction)
    end

    for step <- Range.new(-500, 500) do
      round_trip(step * 98_503, {rem(step * step, 1_440), 1_440})
    end

    for year <- [-100_000_000_000_000_000_000, -400, -100, -4, -1, 0, 1600,
                 1900, 2000, 2024, 2100, 100_000_000_000_000_000_000],
        month <- Range.new(1, 12) do
      day = Calendar.ISO.days_in_month(year, month)
      IO.inspect(Calendar.ISO.naive_datetime_to_iso_days(year, month, day, 23, 59, 59, {999_999, 6}))
    end

    IO.inspect(Calendar.ISO.time_to_day_fraction(12, 34, 56, {123, 6}))
    IO.inspect(Calendar.ISO.time_from_day_fraction({-7, 32}))
    IO.inspect(Calendar.ISO.time_from_day_fraction({87, 32}))

    for {year, month, day} <- [{2018, 2, 30}, {2017, 11, -3}, {2023, 2, 29},
                               {-1, 1, 0}, {1, 2, -2}, {2024, 0, 1}, {2024, 13, 1}] do
      IO.inspect(iso_error(year, month, day))
    end

    IO.puts("completed")
  end

  defp round_trip(day, fraction) do
    {year, month, date, hour, minute, second, microsecond} =
      Calendar.ISO.naive_datetime_from_iso_days({day, fraction})

    reconstructed =
      Calendar.ISO.naive_datetime_to_iso_days(year, month, date, hour, minute, second, microsecond)

    IO.inspect({{year, month, date, hour, minute, second, microsecond}, reconstructed})
  end

  defp iso_error(year, month, day) do
    Calendar.ISO.naive_datetime_to_iso_days(year, month, day, 0, 0, 0, {0, 0})
  rescue
    error in ArgumentError -> {ArgumentError, Exception.message(error)}
    error in FunctionClauseError -> {FunctionClauseError, Exception.message(error)}
  end
end
