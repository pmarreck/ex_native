defmodule NativeGregorianEra do
  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, fraction) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, fraction)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, fraction} = Calendar.ISO.naive_datetime_from_iso_days(days)
    {year + 10_000, month, day, hour, minute, second, fraction}
  end
end

defmodule NativeGregorianTrace do
  def naive_datetime_from_iso_days({day, {parts, width}}) do
    {day, parts, width, 1, 2, 3, {17, 4}}
  end
end

defmodule NativeGregorianNegativeFraction do
  def naive_datetime_to_iso_days(_, _, _, _, _, _, _), do: {1, {-1, 172_800}}
end

defmodule NativeGregorianEpochContract do
  def main do
    dates()
    clocks()
    callback_arguments()
    gregorian_seconds()
    missing_callback()
    IO.puts("completed")
  end

  defp dates do
    for day <- [-9_223_372_036_854_775_809, -146_097, -366, -1, 0, 1, 366, 730_485, 739_310,
                9_223_372_036_854_775_808] do
      date = Date.from_gregorian_days(day)
      era = Date.from_gregorian_days(day, NativeGregorianEra)
      IO.inspect(date_fields(date))
      IO.inspect({Date.to_gregorian_days(date), Date.to_gregorian_days(era)})
      IO.inspect(date_fields(era))
    end

    wall = %{calendar: Calendar.ISO, year: 2024, month: 2, day: 29, hour: 23, minute: 59,
      second: 59, microsecond: {999_999, 6}}
    IO.inspect(Date.to_gregorian_days(wall))
  end

  defp clocks do
    for seconds <- [-9_223_372_036_854_775_809, -86_401, -86_400, -86_399, -1, 0, 1, 86_399, 86_400,
                    63_755_511_991, 9_223_372_036_854_775_808] do
      show_naive(NaiveDateTime.from_gregorian_seconds(seconds))
      show_utc(DateTime.from_gregorian_seconds(seconds))
      show_naive(NaiveDateTime.from_gregorian_seconds(seconds, {5000, 3}))
      show_utc(DateTime.from_gregorian_seconds(seconds, {5000, 3}))
    end

    for fraction <- [{0, 3}, {999_999, 0}, {1_000_000, 6}, {-1, 2}] do
      show_naive(NaiveDateTime.from_gregorian_seconds(86_399, fraction, Calendar.ISO))
      show_utc(DateTime.from_gregorian_seconds(86_399, fraction, Calendar.ISO))
      show_naive(NaiveDateTime.from_gregorian_seconds(-1, fraction, NativeGregorianEra))
      show_utc(DateTime.from_gregorian_seconds(-1, fraction, NativeGregorianEra))
    end
  end

  defp callback_arguments do
    IO.inspect(date_fields(Date.from_gregorian_days(12, NativeGregorianTrace)))
    for seconds <- [-86_401, -1, 0, 86_401] do
      IO.inspect(wall_fields(NaiveDateTime.from_gregorian_seconds(seconds, {371, 2}, NativeGregorianTrace)))
      IO.inspect(wall_fields(DateTime.from_gregorian_seconds(seconds, {371, 2}, NativeGregorianTrace)))
    end
  end

  defp gregorian_seconds do
    for offset <- [-3_601, -1, 0, 1, 3_601] do
      odd = %{calendar: NativeGregorianNegativeFraction, year: 0, month: 1, day: 2, hour: 0, minute: 0,
        second: 0, microsecond: {321, 2}, utc_offset: offset, std_offset: 0}
      IO.inspect({offset, NaiveDateTime.to_gregorian_seconds(odd), DateTime.to_gregorian_seconds(odd)})

      iso = %{calendar: Calendar.ISO, year: 0, month: 1, day: 2, hour: 0, minute: 0, second: 0,
        microsecond: {321, 2}, utc_offset: offset, std_offset: -1}
      IO.inspect({offset, NaiveDateTime.to_gregorian_seconds(iso), DateTime.to_gregorian_seconds(iso)})
    end
  end

  defp missing_callback do
    try do
      DateTime.from_gregorian_seconds(0, {0, 0}, NativeGregorianMissing)
    rescue
      error in UndefinedFunctionError -> IO.inspect({error.module, error.function, error.arity})
    end
  end

  defp date_fields(%{calendar: calendar, year: year, month: month, day: day}), do: {calendar, year, month, day}

  defp wall_fields(%{calendar: calendar, year: year, month: month, day: day, hour: hour, minute: minute,
                     second: second, microsecond: {value, precision}}) do
    {calendar, year, month, day, hour, minute, second, value, precision}
  end

  defp show_naive(value) do
    IO.inspect(wall_fields(value))
    IO.inspect(NaiveDateTime.to_gregorian_seconds(value))
  end

  defp show_utc(%DateTime{time_zone: zone, zone_abbr: abbreviation, utc_offset: utc, std_offset: std} = value) do
    IO.inspect(wall_fields(value))
    IO.inspect({zone, abbreviation, utc, std, DateTime.to_gregorian_seconds(value)})
  end
end
