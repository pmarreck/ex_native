defmodule NativeDateTimeAddCalendar do
  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    {days, {parts, _}} =
      Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, microsecond)

    {days, {div(parts, 500_000), 172_800}}
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, microsecond} = Calendar.ISO.naive_datetime_from_iso_days(days)
    {year + 10_000, month, day, hour, minute, second, microsecond}
  end

  def datetime_to_string(year, month, day, hour, minute, second, microsecond, zone, abbr, utc, std) do
    iso = Calendar.ISO.datetime_to_string(year - 10_000, month, day, hour, minute, second,
      microsecond, zone, abbr, utc, std)
    <<"Other calendar ", iso::binary>>
  end
end

defmodule NativeDateTimeAddDatabase do
  def time_zone_period_from_utc_iso_days({_, {part, width}} = days, "Test/Shift") do
    IO.inspect({:utc_period, days})

    case part * 24 < width do
      true -> {:ok, %{utc_offset: 3_600, std_offset: 0, zone_abbr: "WIN"}}
      false -> {:ok, %{utc_offset: 3_600, std_offset: 3_600, zone_abbr: "SUM"}}
    end
  end

  def time_zone_period_from_utc_iso_days(days, zone) do
    Calendar.UTCOnlyTimeZoneDatabase.time_zone_period_from_utc_iso_days(days, zone)
  end
end

defmodule NativeDateTimeAddFormatContract do
  def main do
    db = NativeDateTimeAddDatabase
    utc = %DateTime{
      calendar: Calendar.ISO, year: 2024, month: 3, day: 31,
      hour: 0, minute: 0, second: 0, microsecond: {0, 2},
      time_zone: "Etc/UTC", zone_abbr: "UTC", utc_offset: 0, std_offset: 0
    }
    zone = %DateTime{
      calendar: Calendar.ISO, year: 2024, month: 3, day: 31,
      hour: 1, minute: 59, second: 59, microsecond: {999_999, 6},
      time_zone: "Test/Shift", zone_abbr: "WIN", utc_offset: 3_600, std_offset: 0
    }
    other = %DateTime{
      calendar: NativeDateTimeAddCalendar, year: 12_024, month: 3, day: 31,
      hour: 1, minute: 59, second: 59, microsecond: {500_000, 1},
      time_zone: "Test/Shift", zone_abbr: "WIN", utc_offset: 3_600, std_offset: 0
    }

    observe(DateTime.add(utc, -1))
    observe(DateTime.add(zone, 1, :microsecond, db))
    observe(DateTime.add(zone, -10, :second, db))
    observe(DateTime.add(other, 1, :second, db))
    observe(DateTime.add(other, 7, 3, db))

    for {amount, unit} <- [
          {-1, :day}, {24, :hour}, {59, :minute}, {-1, :nanosecond},
          {1, :millisecond}, {4, 3}, {6, 1_000_003}
        ] do
      observe(DateTime.add(utc, amount, unit))
    end

    plain = %{calendar: Calendar.ISO, year: 2024, month: 3, day: 31, hour: 0, minute: 0,
      second: 0, microsecond: {0, 0}, time_zone: "Etc/UTC", zone_abbr: "UTC", utc_offset: 0, std_offset: 0}
    observe(DateTime.add(plain, 1, :second, db))

    try do
      DateTime.shift_zone!(plain, "Missing/Zone", db)
    rescue
      caught in ArgumentError ->
        case caught.message do
          <<"cannot shift %{", remainder::binary>> ->
            IO.inspect({:plain_map_error, :binary.match(remainder, "microsecond: {0, 0}") != :nomatch,
              :binary.match(remainder, "to \"Missing/Zone\" time zone, reason: :utc_only_time_zone_database") != :nomatch})
          _ ->
            IO.puts("unexpected plain map error")
        end
    end

    previous = Calendar.get_time_zone_database()
    Calendar.put_time_zone_database(db)
    observe(DateTime.add(zone, 1))
    observe(DateTime.shift_zone!(utc, "Test/Shift"))
    Calendar.put_time_zone_database(previous)

    observe(DateTime.shift_zone!(other, "Etc/UTC", db))
    try do
      DateTime.shift_zone!(utc, "Missing/\"zone")
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      DateTime.shift_zone!(other, "Missing/Zone", db)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      DateTime.add(zone, 1, :minute)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      DateTime.add(other, 1, 3, Calendar.UTCOnlyTimeZoneDatabase)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    for unit <- [:native, 0, -1, "second"] do
      try do
        DateTime.add(utc, 1, unit)
      rescue
        caught in ArgumentError -> IO.puts(caught.message)
      end
    end

    IO.puts(Calendar.ISO.datetime_to_string(2024, 3, 31, 0, 0, 0, {0, 0}, "Etc/UTC", "IGNORED", 0, 0))
    IO.puts(Calendar.ISO.datetime_to_string(-19, 3, 31, 23, 5, 6, {67, 5}, "Test/Shift", "S", -31, 0, :basic))
    IO.puts(Calendar.ISO.datetime_to_string(33_333, 3, 31, 23, 5, 6, {654_321, 6}, "Etc/UTC", "IGNORED", 28_800, -28_800))
    IO.puts("completed")
  end

  defp observe(datetime) do
    IO.inspect({datetime.calendar, datetime.microsecond, datetime.utc_offset, datetime.std_offset})
    IO.puts(DateTime.to_string(datetime))
  end
end
