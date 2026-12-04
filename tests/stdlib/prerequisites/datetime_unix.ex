defmodule NativeUnixOffsetCalendar do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 400, month, day, hour, minute, second, microsecond)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, microsecond} =
      Calendar.ISO.naive_datetime_from_iso_days(days)

    {year + 400, month, day, hour, minute, second, microsecond}
  end
end

defmodule NativeUnixIncompatibleCalendar do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}
end

defmodule NativeDateTimeUnixContract do
  def main do
    observe(DateTime.from_unix(0))
    for value <- [-377_705_116_801, -377_705_116_800, -62_167_219_201, -62_167_219_200,
                  -1, 0, 1, 253_402_300_799, 253_402_300_800] do
      observe(DateTime.from_unix(value, :second))
    end

    for value <- [-1_000_000_001, -999_999, -1, 0, 1, 123_456_789],
        unit <- [:millisecond, :microsecond, :nanosecond] do
      datetime = DateTime.from_unix!(value, unit)
      IO.inspect({value, unit, fields(datetime), DateTime.to_unix(datetime, unit)})
    end

    for frequency <- [1, 10, 37, 100_000, 5_000_000_001] do
      datetime = DateTime.from_unix!(-1, frequency, NativeUnixOffsetCalendar)
      IO.inspect({frequency, fields(datetime), DateTime.to_unix(datetime, frequency)})
    end

    observe(DateTime.from_unix(0, :second, NativeUnixIncompatibleCalendar))
    observe({:ok, DateTime.from_unix!(-62_167_219_200)})
    datetime = DateTime.from_unix!(123_456_789, :microsecond)
    IO.inspect(DateTime.to_unix(datetime))
    offset = %{datetime | utc_offset: -3_600, std_offset: 1_800}
    IO.inspect({DateTime.to_unix(offset, :microsecond), DateTime.to_unix(offset, 37)})
    IO.inspect(unix_error(-377_705_116_801))
    IO.inspect(unit_error(:invalid_unit))
    IO.inspect(unit_error("invalid type"))
    IO.puts("completed")
  end

  defp observe({:ok, datetime}), do: IO.inspect({:ok, fields(datetime)})
  defp observe({:error, :invalid_unix_time}), do: IO.puts("{:error, :invalid_unix_time}")
  defp observe({:error, :incompatible_calendars}), do: IO.puts("{:error, :incompatible_calendars}")

  defp fields(datetime) do
    {datetime.calendar, datetime.year, datetime.month, datetime.day, datetime.hour, datetime.minute,
      datetime.second, datetime.microsecond, datetime.time_zone, datetime.zone_abbr, datetime.utc_offset,
      datetime.std_offset}
  end

  defp unix_error(value) do
    DateTime.from_unix!(value)
    "unexpected Unix conversion success"
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp unit_error(unit) do
    DateTime.from_unix!(0, unit)
    "unexpected time unit success"
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
