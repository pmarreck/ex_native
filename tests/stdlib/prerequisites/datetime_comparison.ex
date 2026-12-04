defmodule NativeFractionComparisonCalendar do
  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    {days, {parts, _}} =
      Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, microsecond)

    {days, {div(parts, 500_000), 172_800}}
  end
end

defmodule NativeDateTimeComparisonContract do
  def main do
    base = datetime(Calendar.ISO, 2024, 1, 1, 0, {500_000, 1}, 0, 0)
    early = datetime(Calendar.ISO, 2023, 12, 31, 23, {750_000, 2}, -3_600, 0)
    late = datetime(Calendar.ISO, 2024, 1, 1, 1, {750_000, 2}, 7_200, -3_600)
    same = datetime(NativeFractionComparisonCalendar, 12_023, 12, 31, 23, {500_000, 1}, -3_600, 0)
    remote = datetime(Calendar.ISO, 2024, 1, 3, 12, {250_000, 2}, 19, 15)
    lower = datetime(Calendar.ISO, -20_001, 12, 31, 23, {0, 0}, -3_600, 0)
    upper = datetime(Calendar.ISO, 81_001, 1, 1, 0, {0, 0}, 0, 0)

    for {left, right} <- [
          {base, early}, {early, base}, {base, late}, {late, base}, {base, same},
          {same, base}, {remote, base}, {base, remote}, {lower, upper}, {upper, lower}
        ] do
      IO.inspect({DateTime.compare(left, right), DateTime.before?(left, right),
        DateTime.after?(left, right), DateTime.diff(left, right)})

      for unit <- [:day, :hour, :minute, :second, :millisecond, :microsecond, :nanosecond, 3, 1_000_003] do
        IO.inspect({unit, DateTime.diff(left, right, unit)})
      end
    end

    for unit <- [:native, :bad_unit, "seconds", 0, -2] do
      try do
        DateTime.diff(base, same, unit)
      rescue
        caught in ArgumentError -> IO.puts(caught.message)
      end
    end

    IO.puts("completed")
  end

  defp datetime(calendar, year, month, day, hour, microsecond, utc_offset, std_offset) do
    %{calendar: calendar, year: year, month: month, day: day, hour: hour,
      minute: 0, second: 0, microsecond: microsecond,
      utc_offset: utc_offset, std_offset: std_offset}
  end
end
