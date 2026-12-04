defmodule NativeComparisonEraCalendar do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    IO.puts("era calendar converted")
    {days, {parts, _}} =
      Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, microsecond)

    {days, {div(parts, 500_000), 172_800}}
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, microsecond} = Calendar.ISO.naive_datetime_from_iso_days(days)
    {year + 10_000, month, day, hour, minute, second, microsecond}
  end

  def naive_datetime_to_string(year, month, day, hour, minute, second, microsecond) do
    iso = Calendar.ISO.naive_datetime_to_string(year - 10_000, month, day, hour, minute, second, microsecond)
    <<"Era ", iso::binary>>
  end
end

defmodule NativeComparisonNoonCalendar do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}

  def naive_datetime_to_string(year, month, day, hour, minute, second, microsecond) do
    iso = Calendar.ISO.naive_datetime_to_string(year, month, day, hour, minute, second, microsecond)
    <<"Noon ", iso::binary>>
  end
end

defmodule NativeNaiveTimeComparisonContract do
  def main do
    iso = %NaiveDateTime{calendar: Calendar.ISO, year: 2024, month: 3, day: 1,
      hour: 0, minute: 0, second: 0, microsecond: {500_000, 1}}
    same_iso = %{calendar: Calendar.ISO, year: 2024, month: 3, day: 1, hour: 0, minute: 0,
      second: 0, microsecond: {500_000, 6}}
    earlier = %NaiveDateTime{calendar: Calendar.ISO, year: 2024, month: 2, day: 29,
      hour: 23, minute: 59, second: 59, microsecond: {750_000, 2}}
    era = %NaiveDateTime{calendar: NativeComparisonEraCalendar, year: 12_024, month: 3, day: 1,
      hour: 0, minute: 0, second: 0, microsecond: {500_000, 1}}
    long_before = %NaiveDateTime{calendar: Calendar.ISO, year: -30_001, month: 12, day: 31,
      hour: 12, minute: 30, second: 15, microsecond: {500_000, 1}}
    noon = %NaiveDateTime{calendar: NativeComparisonNoonCalendar, year: 2024, month: 3, day: 1,
      hour: 0, minute: 0, second: 0, microsecond: {500_000, 1}}

    compare(iso, same_iso)
    compare(iso, earlier)
    compare(earlier, iso)
    compare(era, iso)
    compare(iso, era)
    compare(iso, long_before)

    for unit <- [:day, :hour, :minute, :second, :millisecond, :microsecond, :nanosecond, 3, 1_000_003] do
      IO.inspect({:iso, unit, NaiveDateTime.diff(iso, earlier, unit), NaiveDateTime.diff(earlier, iso, unit)})
      IO.inspect({:era, unit, NaiveDateTime.diff(era, iso, unit), NaiveDateTime.diff(earlier, era, unit)})
      IO.inspect({:before, unit, NaiveDateTime.diff(iso, long_before, unit)})
    end

    IO.puts(NaiveDateTime.to_string(iso))
    IO.puts(NaiveDateTime.to_string(same_iso))
    IO.puts(NaiveDateTime.to_string(era))
    IO.puts(NaiveDateTime.to_string(NaiveDateTime.convert!(iso, NativeComparisonEraCalendar)))
    IO.puts(NaiveDateTime.to_string(NaiveDateTime.convert!(era, Calendar.ISO)))
    IO.puts(Calendar.ISO.naive_datetime_to_string(-19, 2, 28, 2, 3, 4, {500_016, 5}, :basic))
    IO.puts(Calendar.ISO.naive_datetime_to_string(25_000, 12, 29, 2, 3, 4, {0, 0}))

    try do
      NaiveDateTime.compare(noon, long_before)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      NaiveDateTime.diff(iso, noon, :invalid_unit)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      NaiveDateTime.convert!(noon, Calendar.ISO)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      NaiveDateTime.compare(same_iso, noon)
    rescue
      caught in ArgumentError ->
        case caught.message do
          <<"cannot compare %{", remainder::binary>> ->
            IO.inspect({:plain_map_error, :binary.match(remainder, "microsecond: {500000, 6}") != :nomatch,
              :binary.match(remainder, "incompatible day rollover moments") != :nomatch})
          _ -> IO.puts("unexpected plain map error")
        end
    end

    for unit <- [:native, 0, -1, "second"] do
      try do
        NaiveDateTime.diff(iso, earlier, unit)
      rescue
        caught in ArgumentError -> IO.puts(caught.message)
      end
    end

    try do
      NaiveDateTime.diff(iso, era, 0)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    IO.puts("completed")
  end

  defp compare(left, right) do
    IO.inspect({NaiveDateTime.compare(left, right), NaiveDateTime.before?(left, right),
      NaiveDateTime.after?(left, right), NaiveDateTime.diff(left, right)})
    :ok
  end
end
