defmodule NativeDayBoundaryCalendar do
  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, microsecond)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, microsecond} =
      Calendar.ISO.naive_datetime_from_iso_days(days)

    {year + 10_000, month, day, hour, minute, second, microsecond}
  end

  def iso_days_to_beginning_of_day({day, _} = days) do
    IO.inspect({:beginning_callback, days})
    {day, {60_042_000, 86_400_000_000}}
  end

  def iso_days_to_end_of_day({day, _} = days) do
    IO.inspect({:end_callback, days})
    {day, {86_399_812_345, 86_400_000_000}}
  end
end

defmodule NativeCalendarDayBoundariesContract do
  def main do
    for days <- [{-400, {3, 7}}, {0, {0, 1}}, {730_485, {21_005, 27}}, {9_223_372_036_854_775_808, :raw}] do
      IO.inspect(Calendar.ISO.iso_days_to_beginning_of_day(days))
      IO.inspect(Calendar.ISO.iso_days_to_end_of_day(days))
    end

    for precision <- [0, 1, 2, 3, 4, 5, 6] do
      iso = %{calendar: Calendar.ISO, year: -400, month: 2, day: 29, hour: 12,
        minute: 30, second: 16, microsecond: {123_000, precision}}
      alternate = %NaiveDateTime{calendar: NativeDayBoundaryCalendar, year: 12_024, month: 2,
        day: 29, hour: 12, minute: 30, second: 16, microsecond: {123_000, precision}}

      IO.inspect({:iso, fields(NaiveDateTime.beginning_of_day(iso)), fields(NaiveDateTime.end_of_day(iso))})
      IO.inspect({:alternate, fields(NaiveDateTime.beginning_of_day(alternate)),
        fields(NaiveDateTime.end_of_day(alternate))})
    end

    clock = %Time{calendar: NativeDayBoundaryCalendar, hour: 23, minute: 59,
      second: 59, microsecond: {123_456, 6}}
    wall = %{calendar: NativeDayBoundaryCalendar, year: 12_024, month: 2, day: 29,
      hour: 23, minute: 59, second: 59, microsecond: {123_456, 2}}
    instant = %DateTime{calendar: NativeDayBoundaryCalendar, year: 12_024, month: 2, day: 29,
      hour: 23, minute: 59, second: 59, microsecond: {123_456, 6},
      time_zone: "Test/Offset", zone_abbr: "OFF", utc_offset: 3_613, std_offset: -1_800}
    plain = %{calendar: NativeDayBoundaryCalendar, year: 12_024, month: 2, day: 29,
      hour: 23, minute: 59, second: 59, microsecond: {123_456, 6},
      time_zone: "Test/Offset", zone_abbr: "OFF", utc_offset: 3_613, std_offset: -1_800}

    for unit <- [:microsecond, :millisecond, :second] do
      IO.inspect({unit, Calendar.truncate({123_456, 6}, unit), Calendar.truncate({123_456, 2}, unit)})
      IO.inspect({:time, clock_fields(Time.truncate(clock, unit))})
      IO.inspect({:naive, fields(NaiveDateTime.truncate(wall, unit))})
      IO.inspect({:naive_struct, fields(NaiveDateTime.truncate(NaiveDateTime.end_of_day(wall), unit))})
      IO.inspect({:datetime, datetime_fields(DateTime.truncate(instant, unit))})
      IO.inspect({:datetime_map, datetime_fields(DateTime.truncate(plain, unit))})
    end

    IO.inspect(Calendar.truncate(:unchanged, :microsecond))
    IO.inspect(Calendar.truncate(:discarded, :second))
    invalid_precision(:minute)

    IO.puts("completed")
  end

  defp invalid_precision(unit) do
    try do
      Calendar.truncate({0, 0}, unit)
    rescue
      caught in FunctionClauseError -> IO.inspect({caught.module, caught.function, caught.arity})
    end
  end

  defp clock_fields(value) do
    {value.calendar, value.hour, value.minute, value.second, value.microsecond}
  end

  defp fields(value), do: {{value.year, value.month, value.day}, clock_fields(value)}

  defp datetime_fields(value) do
    {fields(value), value.time_zone, value.zone_abbr, value.utc_offset, value.std_offset}
  end
end
