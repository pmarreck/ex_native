defmodule NativeEraOffsetCalendar do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, microsecond)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, microsecond} =
      Calendar.ISO.naive_datetime_from_iso_days(days)

    {year + 10_000, month, day, hour, minute, second, microsecond}
  end
end

defmodule NativeNoonRolloverCalendar do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}
end

defmodule NativeCalendarConversionDatabase do
  def time_zone_periods_from_wall_datetime(%{calendar: Calendar.ISO, month: 4, day: 1}, "Test/Zone") do
    before = %NaiveDateTime{year: 2024, month: 4, day: 1, hour: 0, minute: 0, second: 0}
    after_gap = %NaiveDateTime{year: 2024, month: 4, day: 1, hour: 1, minute: 0, second: 0}
    {:gap, {winter(), before}, {summer(), after_gap}}
  end

  def time_zone_periods_from_wall_datetime(%{calendar: Calendar.ISO, month: 10, day: 27}, "Test/Zone") do
    {:ambiguous, summer(), winter()}
  end

  def time_zone_periods_from_wall_datetime(%{calendar: Calendar.ISO, month: 7}, "Test/Zone") do
    {:ok, summer()}
  end

  def time_zone_periods_from_wall_datetime(_datetime, _time_zone), do: {:error, :time_zone_not_found}

  defp summer, do: %{std_offset: 3_600, utc_offset: 3_600, zone_abbr: "SUM"}
  defp winter, do: %{std_offset: 0, utc_offset: 3_600, zone_abbr: "WIN"}
end

defmodule NativeNonISODateTimeContract do
  def main do
    leap_date = wall(NativeEraOffsetCalendar, 11_996, 2, 29, 23, 59, {123_000, 3})
    IO.inspect(naive_result(NaiveDateTime.convert(leap_date, Calendar.ISO)))
    {:ok, in_iso} = NaiveDateTime.convert(leap_date, Calendar.ISO)
    IO.inspect(naive_result(NaiveDateTime.convert(in_iso, NativeEraOffsetCalendar)))
    IO.inspect(naive_result(NaiveDateTime.convert(leap_date, NativeEraOffsetCalendar)))
    IO.inspect(naive_result(NaiveDateTime.convert(leap_date, NativeNoonRolloverCalendar)))

    for {calendar, year, month, day, zone} <- [
          {NativeEraOffsetCalendar, 12_024, 7, 1, "Test/Zone"},
          {NativeEraOffsetCalendar, 12_024, 10, 27, "Test/Zone"},
          {NativeEraOffsetCalendar, 12_024, 4, 1, "Test/Zone"},
          {NativeEraOffsetCalendar, 12_024, 1, 1, "Missing/Zone"},
          {NativeNoonRolloverCalendar, 2024, 7, 1, "Test/Zone"},
          {NativeNoonRolloverCalendar, 2024, 7, 1, "Etc/UTC"}
        ] do
      local = wall(calendar, year, month, day, 0, 30, {120_000, 2})
      observe_datetime(DateTime.from_naive(local, zone, NativeCalendarConversionDatabase))
    end

    {:ok, utc} = DateTime.from_naive(in_iso, "Etc/UTC", NativeCalendarConversionDatabase)
    observe_datetime(DateTime.convert(utc, NativeEraOffsetCalendar))
    observe_datetime(DateTime.convert(utc, NativeNoonRolloverCalendar))
    IO.puts("completed")
  end

  defp wall(calendar, year, month, day, hour, minute, microsecond) do
    %NaiveDateTime{calendar: calendar, year: year, month: month, day: day,
      hour: hour, minute: minute, second: 0, microsecond: microsecond}
  end

  defp naive_result({:ok, value}), do: {:ok, fields(value)}
  defp naive_result({:error, reason}), do: {:error, reason}

  defp observe_datetime({:ok, value}) do
    IO.inspect({:ok, datetime_fields(value)})
    :ok
  end

  defp observe_datetime({:gap, first, second}) do
    IO.inspect({:gap, datetime_fields(first), datetime_fields(second)})
    :ok
  end

  defp observe_datetime({:ambiguous, first, second}) do
    IO.inspect({:ambiguous, datetime_fields(first), datetime_fields(second)})
    :ok
  end

  defp observe_datetime({:error, :incompatible_calendars}),
    do: IO.puts("{:error, :incompatible_calendars}")

  defp observe_datetime({:error, :time_zone_not_found}),
    do: IO.puts("{:error, :time_zone_not_found}")

  defp datetime_fields(value) do
    {fields(value), value.time_zone, value.zone_abbr, value.utc_offset, value.std_offset}
  end

  defp fields(value) do
    {value.calendar, value.year, value.month, value.day, value.hour, value.minute,
      value.second, value.microsecond}
  end
end
