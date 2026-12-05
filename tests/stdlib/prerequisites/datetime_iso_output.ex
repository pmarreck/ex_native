defmodule NativeISOOutputEra do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, fraction) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, fraction)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, fraction} = Calendar.ISO.naive_datetime_from_iso_days(days)
    {year + 10_000, month, day, hour, minute, second, fraction}
  end
end

defmodule NativeISOOutputNoon do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}

  def naive_datetime_to_string(year, month, day, hour, minute, second, fraction) do
    Calendar.ISO.naive_datetime_to_string(year, month, day, hour, minute, second, fraction)
  end

  def datetime_to_string(year, month, day, hour, minute, second, fraction, zone, abbreviation, utc, std) do
    Calendar.ISO.datetime_to_string(year, month, day, hour, minute, second, fraction, zone, abbreviation, utc, std)
  end
end

defmodule NativeDateTimeISOOutputContract do
  def main do
    fixed_offset_examples()
    calendar_examples()
    error_examples()
    IO.puts("completed")
  end

  defp fixed_offset_examples do
    for {year, month, day, hour, minute, second, fraction} <- [
          {2000, 2, 29, 23, 0, 7, {123_456, 4}},
          {0, 1, 1, 0, 0, 0, {7, 6}},
          {-400, 2, 29, 0, 1, 0, {127_456, 2}},
          {12_345, 12, 31, 23, 59, 59, {12_345, 0}}
        ] do
      for {zone, utc, std} <- [
            {"Etc/UTC", 0, 0}, {"Etc/UTC", 1, -1}, {"Etc/UTC", 3_630, 30},
            {"Example/Signed", -14_403, 0}, {"Example/Signed", 3_600, -3_600},
            {"Example/Zero", 0, 0}
          ] do
        datetime = %DateTime{calendar: Calendar.ISO, year: year, month: month, day: day,
          hour: hour, minute: minute, second: second, microsecond: fraction,
          time_zone: zone, zone_abbr: "ABBR", utc_offset: utc, std_offset: std}

        IO.puts(DateTime.to_iso8601(datetime))
        IO.puts(DateTime.to_iso8601(datetime, :basic))
        IO.puts(NaiveDateTime.to_iso8601(datetime))

        for {format, offset} <- [
              {:extended, 0}, {:basic, 0}, {:extended, -1}, {:extended, 1},
              {:basic, 3_660}, {:extended, -14_403}, {:basic, 90_010}, {:extended, 1_000_000_000}
            ] do
          IO.puts(DateTime.to_iso8601(datetime, format, offset))
        end
      end
    end
  end

  defp calendar_examples do
    {:ok, utc, printed_offset} = DateTime.from_iso8601("2024-03-01T00:00:01.123+01:30")
    era = DateTime.convert!(utc, NativeISOOutputEra)
    IO.inspect({era.calendar, era.year, era.month, era.day, era.microsecond})
    IO.puts(DateTime.to_iso8601(era))
    IO.puts(DateTime.to_iso8601(era, :extended, printed_offset))
    IO.puts(DateTime.to_iso8601(era, :basic, printed_offset))
    restored = DateTime.convert!(era, Calendar.ISO)
    IO.inspect(restored === utc)
    IO.puts(NaiveDateTime.to_iso8601(era, :basic))

    naive = NaiveDateTime.from_iso8601!("-0001-12-31T23:59:59,9999")
    IO.puts(NaiveDateTime.to_iso8601(naive))
    IO.puts(NaiveDateTime.to_iso8601(naive, :basic))

    wall = %{calendar: Calendar.ISO, year: 2000, month: 2, day: 29, hour: 1, minute: 2,
      second: 3, microsecond: {4, 6}}
    iso_map = %{calendar: Calendar.ISO, year: 2000, month: 2, day: 29, hour: 1, minute: 2,
      second: 3, microsecond: {4, 6}, utc_offset: 3_600, std_offset: 0}
    zoned_map = %{calendar: Calendar.ISO, year: 2000, month: 2, day: 29, hour: 1, minute: 2,
      second: 3, microsecond: {4, 6}, utc_offset: 3_600, std_offset: 0, time_zone: "Example/NoAbbreviation"}
    IO.puts(NaiveDateTime.to_iso8601(wall, :basic))
    IO.puts(DateTime.to_iso8601(iso_map, :extended, 0))
    IO.puts(DateTime.to_iso8601(zoned_map, :basic))

    for width <- [0, 1, 2, 3, 4, 5, 6] do
      value = %{utc | microsecond: {129_876, width}}
      IO.puts(DateTime.to_iso8601(value, :extended, nil))
      IO.puts(DateTime.to_iso8601(value, :basic, -23_459))
      IO.puts(NaiveDateTime.to_iso8601(value))
    end
  end

  defp error_examples do
    noon = %DateTime{calendar: NativeISOOutputNoon, year: 2000, month: 3, day: 1,
      hour: 3, minute: 0, second: 7, microsecond: {0, 0},
      time_zone: "Example/Noon", zone_abbr: "NOON", utc_offset: 3_600, std_offset: 0}

    try do
      DateTime.to_iso8601(noon)
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    naive_noon = %NaiveDateTime{calendar: NativeISOOutputNoon, year: 2000, month: 3, day: 1,
      hour: 3, minute: 0, second: 7, microsecond: {0, 0}}

    try do
      NaiveDateTime.to_iso8601(naive_noon)
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    try do
      NaiveDateTime.to_iso8601(noon)
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    utc = %DateTime{calendar: Calendar.ISO, year: 2000, month: 3, day: 1,
      hour: 3, minute: 0, second: 7, microsecond: {0, 0},
      time_zone: "Etc/UTC", zone_abbr: "UTC", utc_offset: 0, std_offset: 0}

    for offset <- [0, :invalid] do
      try do
        IO.puts(DateTime.to_iso8601(utc, :extended, offset))
      rescue
        ArithmeticError -> IO.puts("invalid offset")
      end
    end
  end
end
