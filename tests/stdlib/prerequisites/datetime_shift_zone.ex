defmodule NativeHalfSecondCalendar do
  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    {days, {parts, _}} =
      Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, microsecond)

    # Deliberately leave the fraction unnormalized so the database can
    # distinguish a zero offset from an arithmetic round trip.
    {days - 1, {div(parts, 500_000) + 172_800, 172_800}}
  end

  def naive_datetime_from_iso_days({days, {parts, denominator}}) do
    normalized = Calendar.ISO.add_day_fraction_to_iso_days({days, {parts, denominator}}, 0, denominator)
    {year, month, day, hour, minute, second, microsecond} =
      Calendar.ISO.naive_datetime_from_iso_days(normalized)

    {year + 10_000, month, day, hour, minute, second, microsecond}
  end
end

defmodule NativeUTCPeriodDatabase do
  def time_zone_period_from_utc_iso_days(iso_days, "Test/West") do
    IO.inspect({:west_period, iso_days})
    {:ok, %{utc_offset: -28_817, std_offset: 3_600, zone_abbr: "WEST"}}
  end

  def time_zone_period_from_utc_iso_days(iso_days, "Test/East") do
    IO.inspect({:east_period, iso_days})
    {:ok, %{utc_offset: 3_615, std_offset: 0, zone_abbr: "EAST"}}
  end

  def time_zone_period_from_utc_iso_days(iso_days, "Etc/UTC") do
    IO.inspect({:utc_period, iso_days})
    {:ok, %{utc_offset: 0, std_offset: 0, zone_abbr: "UTC"}}
  end

  def time_zone_period_from_utc_iso_days(iso_days, "Test/Invalid") do
    IO.inspect({:invalid_period, iso_days})
    {:ok, %{utc_offset: 0, zone_abbr: "INVALID"}}
  end

  def time_zone_period_from_utc_iso_days(iso_days, zone) do
    IO.inspect({:missing_period, iso_days, zone})
    {:error, :time_zone_not_found}
  end
end

defmodule NativeDateTimeShiftZoneContract do
  def main do
    db = NativeUTCPeriodDatabase
    iso = %DateTime{
      calendar: Calendar.ISO, year: 2024, month: 1, day: 1,
      hour: 0, minute: 0, second: 15, microsecond: {120_000, 2},
      time_zone: "Etc/UTC", zone_abbr: "UTC", utc_offset: 0, std_offset: 0
    }
    other = %DateTime{
      calendar: NativeHalfSecondCalendar, year: 12_024, month: 1, day: 1,
      hour: 0, minute: 0, second: 0, microsecond: {500_000, 1},
      time_zone: "Test/Zero", zone_abbr: "ZERO", utc_offset: 3_600, std_offset: -3_600
    }

    {:ok, west} = DateTime.shift_zone(iso, "Test/West", db)
    observe({:ok, west})
    observe(DateTime.shift_zone(west, "Test/East", db))
    observe(DateTime.shift_zone(west, "Etc/UTC"))
    observe(DateTime.shift_zone(other, "Test/West", db))
    observe(DateTime.shift_zone(other, "Etc/UTC", db))
    observe(DateTime.shift_zone(iso, "Missing/Zone", db))
    observe(DateTime.shift_zone(iso, "Missing/Zone"))

    marker = %{time_zone: "Test/Same", marker: :unchanged}
    IO.inspect(DateTime.shift_zone(marker, "Test/Same", NativeNonexistentPeriodDatabase) == {:ok, marker})

    try do
      DateTime.shift_zone(iso, "Test/Invalid", db)
    rescue
      CaseClauseError -> IO.puts("invalid period result")
    end

    prior = Calendar.get_time_zone_database()
    Calendar.put_time_zone_database(db)
    observe(DateTime.shift_zone(iso, "Test/West"))
    Calendar.put_time_zone_database(prior)

    for {days, amount, denominator} <- [
          {{0, {5, 12}}, -6, 12},
          {{-1, {1, 3}}, 1, 2},
          {{-1, {1, 3}}, -7, 2},
          {{2, {11, 12}}, 1, 12},
          {{0, {50, 100}}, 0, 4},
          {{10, {49, -3}}, -18, 12},
          {{0, {9_223_372_036_854_775_807, 17}}, 9_223_372_036_854_775_807, 23}
        ] do
      IO.inspect(Calendar.ISO.add_day_fraction_to_iso_days(days, amount, denominator))
    end

    IO.puts("completed")
  end

  defp observe({:ok, result}) do
    IO.inspect({result.calendar, {result.year, result.month, result.day},
      {result.hour, result.minute, result.second, result.microsecond},
      {result.time_zone, result.zone_abbr, result.utc_offset, result.std_offset}})

    :ok
  end

  defp observe({:error, :utc_only_time_zone_database}), do: IO.puts("UTC-only database")
  defp observe({:error, :time_zone_not_found}), do: IO.puts("zone not found")
end
