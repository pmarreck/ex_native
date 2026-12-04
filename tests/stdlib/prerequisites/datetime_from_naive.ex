defmodule NativeDateTimeProvider do
  def time_zone_periods_from_wall_datetime(_, "Etc/UTC") do
    :erlang.error(RuntimeError.exception("UTC must bypass the provider"))
  end

  def time_zone_periods_from_wall_datetime(_, "Fixture/Normal"), do: {:ok, standard()}

  def time_zone_periods_from_wall_datetime(_, "Fixture/Overlap") do
    {:ambiguous, summer(), standard()}
  end

  def time_zone_periods_from_wall_datetime(wall, "Fixture/Gap") do
    before = %{wall | hour: 0, minute: 0, second: 0, microsecond: {0, 0}}
    after_gap = %{before | hour: 1}
    {:gap, {standard(), before}, {summer(), after_gap}}
  end

  def time_zone_periods_from_wall_datetime(_, _), do: {:error, :time_zone_not_found}

  defp standard, do: %{std_offset: 0, utc_offset: 3_600, zone_abbr: "FST"}
  defp summer, do: %{std_offset: 3_600, utc_offset: 3_600, zone_abbr: "FDT"}
end

defmodule NativeDateTimeFromNaiveContract do
  def main do
    wall = date(2024, 3, 1, {123_456, 6})
    print(:utc, DateTime.from_naive(wall, "Etc/UTC", NativeDateTimeProvider))
    print(:normal, DateTime.from_naive(wall, "Fixture/Normal", NativeDateTimeProvider))
    print(:overlap, DateTime.from_naive(wall, "Fixture/Overlap", NativeDateTimeProvider))
    print(:gap, DateTime.from_naive(wall, "Fixture/Gap", NativeDateTimeProvider))
    print(:missing, DateTime.from_naive(wall, "Fixture/Missing", NativeDateTimeProvider))
    print(:utc_only, DateTime.from_naive(wall, "Fixture/Normal", Calendar.UTCOnlyTimeZoneDatabase))
    IO.inspect({:utc_database,
      database_fields(Calendar.UTCOnlyTimeZoneDatabase.time_zone_period_from_utc_iso_days({0, {0, 1}}, "Fixture/Missing"))})
    IO.inspect({:utc_database_success,
      database_fields(Calendar.UTCOnlyTimeZoneDatabase.time_zone_period_from_utc_iso_days({0, {0, 1}}, "Etc/UTC"))})
    IO.inspect({:missing_update, missing_update(wall, :unknown)})

    for {input, amount} <- [
          {date(-400, 3, 1, {0, 0}), -1},
          {date(-100, 3, 1, {0, 0}), -1},
          {date(0, 1, 1, {0, 0}), -1},
          {date(1900, 3, 1, {0, 0}), -1},
          {date(2000, 3, 1, {0, 0}), -1},
          {date(2399, 12, 31, {999_999, 6}), 86_400},
          {date(2024, 3, 1, {123_456, 6}), 146_097 * 86_400},
          {date(2024, 3, 1, {123_456, 6}), -146_097 * 86_400}
        ] do
      IO.inspect(wall_fields(NaiveDateTime.add(input, amount)))
    end

    IO.inspect({:ns_fraction, wall_fields(NaiveDateTime.add(wall, -1, :nanosecond))})
    IO.inspect({:odd_frequency, wall_fields(NaiveDateTime.add(wall, -37, 119))})
    IO.inspect({:milliseconds, wall_fields(NaiveDateTime.add(wall, 1, :millisecond))})
    IO.inspect({:hours, wall_fields(NaiveDateTime.add(wall, -1, :hour))})
    IO.inspect({:minutes, wall_fields(NaiveDateTime.add(wall, -1, :minute))})
    IO.inspect({:days, wall_fields(NaiveDateTime.add(wall, -1, :day))})
    IO.puts("completed")
  end

  defp date(year, month, day, microseconds) do
    %NaiveDateTime{year: year, month: month, day: day, hour: 0, minute: 0,
      second: 0, microsecond: microseconds, calendar: Calendar.ISO}
  end

  defp missing_update(wall, key) do
    _ = %{wall | key => :unexpected}
    :unexpected
  rescue
    error in KeyError -> {error.key, error.term}
  end

  defp print(label, {:ok, value}), do: IO.inspect({label, :ok, fields(value)})
  defp print(label, {:ambiguous, first, last}), do: IO.inspect({label, :ambiguous, fields(first), fields(last)})
  defp print(label, {:gap, first, last}), do: IO.inspect({label, :gap, fields(first), fields(last)})
  defp print(label, {:error, reason}) when is_atom(reason),
    do: IO.inspect({label, :error, reason})

  defp database_fields({:ok, period}), do: {:ok, period.utc_offset, period.std_offset, period.zone_abbr}
  defp database_fields({:error, reason}) when is_atom(reason), do: {:error, reason}

  defp fields(value) do
    {wall_fields(value), value.time_zone, value.utc_offset, value.std_offset, value.zone_abbr}
  end

  defp wall_fields(value) do
    {value.calendar, value.year, value.month, value.day, value.hour, value.minute,
      value.second, value.microsecond}
  end
end
