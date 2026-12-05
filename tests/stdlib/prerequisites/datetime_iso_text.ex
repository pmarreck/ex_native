defmodule NativeDateTimeTextEra do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, fraction) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, fraction)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, fraction} = Calendar.ISO.naive_datetime_from_iso_days(days)
    {year + 10_000, month, day, hour, minute, second, fraction}
  end
end

defmodule NativeDateTimeTextNoon do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}
end

defmodule NativeDateTimeISOTextContract do
  def main do
    extended_observations()
    basic_observations()
    converted_observations()
    IO.puts("completed")
  end

  defp extended_observations do
    for input <- ["2015-01-23T23:50:07.123+02:30", "2015-01-23 23:50:07,0123456789-02:30",
                  "2024-03-01T00:00:00.999999+00:01", "2024-02-29T23:59:59.9-00:01",
                  "0000-01-01T00:00:00+01", "0000-12-31T23:59:59-23:59",
                  "-0001-12-31T23:59:59-0001", "-0400-02-29T00:00:00Z",
                  "+9999-12-31T23:59:59-0100", "-9999-01-01T00:00:00+0100",
                  "2024-02-29T23:50:07Z", "2024-02-29T23:50:07",
                  "2024-02-29T23:50:07-00:00", "2024-02-29T23:50:07-0000",
                  "2024-02-29T23:50:07-00", "2024-02-29T23:50:07+00:60",
                  "2024-02-29T23:50:07+24:00", "2024-02-29T23:50:07+05:30:15",
                  "2024-02-30T23:59:59Z", "2024-02-30T24:00:00",
                  "2024-02-30T24:00:00.0A", "2024-02-29T24:00:00",
                  "2024-02-29T23:59:60Z", "2024-02-29T23:50:07.",
                  "2024-02-29T23:50:07..1Z", "2024-02-29TT23:50:07Z",
                  "2024-02-29t23:50:07Z", "2024-02-29  23:50:07Z",
                  "20240229T23:50:07Z", "2024-02-29T235007Z", "2024-02-29",
                  "２０２４-02-29T23:50:07Z", "", <<255>>] do
      IO.inspect(input)
      observe_naive_fields(Calendar.ISO.parse_naive_datetime(input))
      observe_utc_fields(Calendar.ISO.parse_utc_datetime(input))
      observe_naive(NaiveDateTime.from_iso8601(input))
      observe_datetime(DateTime.from_iso8601(input))
    end
  end

  defp basic_observations do
    for input <- ["20240229T235007Z", "20240229 235007.123+0230",
                  "-01000228T235959-0001", "+20240301T000000+0100",
                  "20240229T235007", "20240229T235007-00:00",
                  "20240229T23:50:07Z", "2024-02-29T235007Z", "20240229T23500AZ"] do
      IO.inspect(input)
      observe_naive_fields(Calendar.ISO.parse_naive_datetime(input, :basic))
      observe_utc_fields(Calendar.ISO.parse_utc_datetime(input, :basic))
      observe_datetime(DateTime.from_iso8601(input, :basic))
      observe_datetime(DateTime.from_iso8601(input, Calendar.ISO, :basic))
    end
  end

  defp converted_observations do
    input = "2024-03-01T00:00:01.123+01:00"
    observe_naive(NaiveDateTime.from_iso8601(input, NativeDateTimeTextEra))
    observe_naive(NaiveDateTime.from_iso8601(input, NativeDateTimeTextNoon))
    observe_datetime(DateTime.from_iso8601(input, NativeDateTimeTextEra))
    observe_datetime(DateTime.from_iso8601(input, NativeDateTimeTextNoon))
    observe_datetime(DateTime.from_iso8601(input, Calendar.ISO, :extended))
    observe_datetime(DateTime.from_iso8601("20240301T000001.123+0100", NativeDateTimeTextEra, :basic))
    observe_naive_value(NaiveDateTime.from_iso8601!(input))
    observe_naive_value(NaiveDateTime.from_iso8601!(input, NativeDateTimeTextEra))

    try do
      NaiveDateTime.from_iso8601!("2024-02-30T01:02:03")
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      NaiveDateTime.from_iso8601!(input, NativeDateTimeTextNoon)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end
  end

  defp observe_naive_fields({:ok, {year, month, day, hour, minute, second, {value, precision}}}) do
    IO.inspect({:ok, year, month, day, hour, minute, second, value, precision})
  end

  defp observe_naive_fields({:error, reason}), do: IO.inspect({:error, reason})

  defp observe_utc_fields({:ok, {year, month, day, hour, minute, second, {value, precision}}, offset}) do
    IO.inspect({:ok, year, month, day, hour, minute, second, value, precision, offset})
  end

  defp observe_utc_fields({:error, reason}), do: IO.inspect({:error, reason})

  defp observe_naive({:ok, wall}), do: observe_naive_value(wall)
  defp observe_naive({:error, reason}), do: IO.inspect({:error, reason})

  defp observe_naive_value(%NaiveDateTime{calendar: calendar, year: year, month: month, day: day,
                             hour: hour, minute: minute, second: second, microsecond: fraction}) do
    IO.inspect({:ok, calendar, year, month, day, hour, minute, second, fraction})
  end

  defp observe_datetime({:ok, %DateTime{calendar: calendar, year: year, month: month, day: day,
                             hour: hour, minute: minute, second: second, microsecond: fraction,
                             time_zone: zone, zone_abbr: abbr, utc_offset: utc, std_offset: std}, offset}) do
    IO.inspect({:ok, calendar, year, month, day, hour, minute, second, fraction})
    IO.inspect({zone, abbr, utc, std, offset})
  end

  defp observe_datetime({:error, reason}), do: IO.inspect({:error, reason})
end
