defmodule NativeISOTextEra do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, fraction) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, fraction)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, fraction} = Calendar.ISO.naive_datetime_from_iso_days(days)
    {year + 10_000, month, day, hour, minute, second, fraction}
  end
end

defmodule NativeISOTextClock do
  def time_to_day_fraction(hour, minute, second, fraction) do
    Calendar.ISO.time_to_day_fraction(hour - 1, minute, second, fraction)
  end

  def time_from_day_fraction(fraction) do
    {hour, minute, second, microsecond} = Calendar.ISO.time_from_day_fraction(fraction)
    {hour + 1, minute, second, microsecond}
  end
end

defmodule NativeISOTextNoon do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}
end

defmodule NativeCalendarISOTextContract do
  def main do
    date_inputs()
    time_inputs()
    conversions()
    errors()
    IO.puts("completed")
  end

  defp date_inputs do
    for input <- ["2000-02-29", "1900-02-29", "0000-02-29", "-0400-02-29",
                  "-0100-02-29", "-0000-01-01", "+2024-12-31", "9999-12-31",
                  "2024-00-01", "2024-13-01", "2024-01-00", "2024-04-31",
                  "2024-1-02", "2024:01:02", "20240102", "+20240102", "-20240102",
                  "20240132", "020240102", "10000-01-01", "2024-01-02Z", "2024-01-02 ",
                  "2024-01-0A", "2024-01-０２", "", <<255>>] do
      IO.inspect({input, Calendar.ISO.parse_date(input), Calendar.ISO.parse_date(input, :basic),
        Calendar.ISO.parse_date(input, :extended), date_result(Date.from_iso8601(input))})
    end
  end

  defp time_inputs do
    for input <- ["00:00:00", "T23:50:07", "T23:50:07Z", "23:50:07+01:00",
                  "23:50:07-00:00", "23:50:07-0000", "23:50:07-00", "23:50:07+00:00",
                  "23:50:07+2359", "23:50:07-23:59", "23:50:07+23", "23:50:07+24",
                  "23:50:07+00:60", "23:50:07+00:1A", "23:50:07+01:00:00", "23:50:07  ",
                  "23:50:07.0", "23:50:07.01", "23:50:07.012", "23:50:07.0123",
                  "23:50:07.01234", "23:50:07.012345", "23:50:07.0123456Z",
                  "23:50:07,0123456789123456789+0130", "235007,789-04:30", "T235007Z",
                  "24:00:00", "00:60:00", "23:59:60", "24:00:00A", "23:50:07.",
                  "23:50:07.Z", "23:50:07.1Zx", "23:50:7", "2A:50:07", "23:50:０７",
                  "t23:50:07", "2015-01-23 23:50:07", "", <<255>>] do
      IO.inspect(input)
      observe_clock(Calendar.ISO.parse_time(input))
      observe_clock(Calendar.ISO.parse_time(input, :basic))
      observe_clock(Calendar.ISO.parse_time(input, :extended))
      observe_time(Time.from_iso8601(input))
    end
  end

  defp conversions do
    date = Date.from_iso8601!("-0400-02-29")
    era = Date.from_iso8601!("2024-02-29", NativeISOTextEra)
    IO.inspect(date_result(Date.from_iso8601("2024-02-29", NativeISOTextEra)))
    IO.inspect(date_result(Date.from_iso8601("2024-02-29", NativeISOTextNoon)))
    IO.inspect({Date.to_iso8601(date), Date.to_iso8601(date, :basic),
      Date.to_iso8601(era), Date.to_iso8601(era, :basic)})
    date_fields = %{calendar: Calendar.ISO, year: 20_024, month: 2, day: 29}
    IO.inspect({Date.to_iso8601(date_fields), Date.to_iso8601(date_fields, :basic)})

    time = Time.from_iso8601!("10:20:30.015")
    converted = Time.from_iso8601!("10:20:30,015+05:00", NativeISOTextClock)
    observe_time(Time.from_iso8601("10:20:30,015", NativeISOTextClock))
    IO.inspect({Time.to_iso8601(time), Time.to_iso8601(time, :basic),
      Time.to_iso8601(converted), Time.to_iso8601(converted, :basic)})
    clock_fields = %{calendar: Calendar.ISO, hour: 7, minute: 5, second: 3, microsecond: {123_456, 4}}
    IO.inspect({Time.to_iso8601(clock_fields), Time.to_iso8601(clock_fields, :basic)})
    IO.inspect({Calendar.ISO.time_to_string(23, 50, 7, {29, 6}),
      Calendar.ISO.time_to_string(23, 50, 7, {999_999, 0}, :basic)})
  end

  defp errors do
    try do
      Date.from_iso8601!("2024-02-30")
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      Date.from_iso8601!("2024-02-29", NativeISOTextNoon)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      Time.from_iso8601!("23:59:60")
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      Time.from_iso8601!("\n\"")
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    for format <- [:extended, :unsupported] do
      try do
        observe_clock(Calendar.ISO.parse_time("23:50:07", format))
      rescue
        FunctionClauseError -> IO.puts("invalid time format argument")
      end
    end

    try do
      Calendar.ISO.parse_date(20240101)
    rescue
      FunctionClauseError -> IO.puts("invalid date input type")
    end
  end

  defp date_result({:ok, date}), do: {:ok, {date.calendar, date.year, date.month, date.day}}
  defp date_result({:error, reason}), do: {:error, reason}

  defp observe_clock({:ok, {hour, minute, second, {microsecond, precision}}}) do
    IO.inspect({:ok, hour, minute, second, microsecond, precision})
  end

  defp observe_clock({:error, reason}), do: IO.inspect({:error, reason})

  defp observe_time({:ok, %Time{calendar: calendar, hour: hour, minute: minute,
                            second: second, microsecond: {microsecond, precision}}}) do
    IO.inspect({:ok, calendar, hour, minute, second, microsecond, precision})
  end

  defp observe_time({:error, reason}), do: IO.inspect({:error, reason})
end
