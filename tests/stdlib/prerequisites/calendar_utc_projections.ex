defmodule NativeUTCProjectionCalendar do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def naive_datetime_from_iso_days({day, {parts, 86_400_000_000}})
      when {day > 719_528, parts >= 0, parts < 86_400_000_000} == {true, true, true} do
    {12_024, 2, 29, 7, 8, 9, {654_321, 6}}
  end

  def time_from_day_fraction({parts, 86_400_000_000})
      when {parts >= 0, parts < 86_400_000_000} == {true, true} do
    {10, 11, 12, {765_432, 6}}
  end
end

defmodule NativeUTCProjectionNoon do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}
end

defmodule NativeCalendarUTCProjectionsContract do
  def main do
    iso_clock_samples()
    custom_clock_samples()
    clock_errors()
    projections()
    IO.puts("completed")
  end

  defp iso_clock_samples do
    observe_time(Time.utc_now(), 6)
    observe_naive(NaiveDateTime.utc_now(), 6)
    observe_date(Date.utc_today())
    observe_date(Date.utc_today(Calendar.ISO))
    IO.inspect(Date.utc_today(:second).calendar)

    for {unit, expected} <- [{:native, 6}, {:microsecond, 6}, {:millisecond, 3}, {:second, 0}] do
      IO.inspect(unit)
      observe_time(Time.utc_now(unit), expected)
      observe_time(Time.utc_now(unit, Calendar.ISO), expected)
      observe_naive(NaiveDateTime.utc_now(unit), expected)
      observe_naive(NaiveDateTime.utc_now(unit, Calendar.ISO), expected)
    end
  end

  defp custom_clock_samples do
    show_time(Time.utc_now(NativeUTCProjectionCalendar))
    show_naive(NaiveDateTime.utc_now(NativeUTCProjectionCalendar))
    show_date(Date.utc_today(NativeUTCProjectionCalendar))

    for unit <- [:native, :microsecond, :millisecond, :second] do
      show_time(Time.utc_now(unit, NativeUTCProjectionCalendar))
      show_naive(NaiveDateTime.utc_now(unit, NativeUTCProjectionCalendar))
    end
  end

  defp clock_errors do
    for unit <- [:second, :nanosecond, :unsupported] do
      try do
        observe_time(Time.utc_now(unit, Calendar.ISO), 0)
      rescue
        FunctionClauseError -> IO.puts("unsupported Time UTC unit")
      end

      try do
        observe_naive(NaiveDateTime.utc_now(unit, Calendar.ISO), 0)
      rescue
        FunctionClauseError -> IO.puts("unsupported NaiveDateTime UTC unit")
      end
    end

    try do
      NaiveDateTime.utc_now(:second, NativeUTCProjectionNoon)
    rescue
      ArgumentError -> IO.puts("incompatible naive UTC calendar")
    end

    try do
      Date.utc_today(NativeUTCProjectionNoon)
    rescue
      CaseClauseError -> IO.puts("incompatible UTC date calendar")
    end
  end

  defp projections do
    zoned = %DateTime{calendar: Calendar.ISO, year: 2024, month: 2, day: 29, hour: 23, minute: 59,
      second: 58, microsecond: {123_456, 4}, utc_offset: -14_400, std_offset: 0,
      time_zone: "Example/West", zone_abbr: "W"}
    show_date(DateTime.to_date(zoned))
    show_time(DateTime.to_time(zoned))
    naive = DateTime.to_naive(zoned)
    show_naive(naive)
    show_date(NaiveDateTime.to_date(naive))
    show_time(NaiveDateTime.to_time(naive))

    tagged = %{calendar: NativeUTCProjectionCalendar, year: 17, month: 13, day: 30,
      hour: 27, minute: 58, second: 57, microsecond: {11, 2}, time_zone: nil}
    show_date(DateTime.to_date(tagged))
    show_time(DateTime.to_time(tagged))
    show_date(NaiveDateTime.to_date(tagged))
    show_time(NaiveDateTime.to_time(tagged))

    naive_map = %{calendar: Calendar.ISO, year: 2024, month: 2, day: 29,
      hour: 1, minute: 2, second: 3, microsecond: {5, 6}}
    show_date(NaiveDateTime.to_date(naive_map))
    show_time(NaiveDateTime.to_time(naive_map))

    for candidate <- [tagged, naive_map] do
      try do
        show_naive(DateTime.to_naive(candidate))
      rescue
        FunctionClauseError -> IO.puts("missing time zone field")
      end
    end
  end

  defp observe_time(%Time{calendar: calendar, hour: h, minute: m, second: s, microsecond: {value, precision}}, expected) do
    IO.inspect({calendar, Calendar.ISO.valid_time?(h, m, s, {value, precision}),
      precision == expected, quantized?(value, precision)})
  end

  defp observe_naive(%NaiveDateTime{calendar: calendar, year: y, month: month, day: d, hour: h, minute: m,
                         second: s, microsecond: {value, precision}}, expected) do
    IO.inspect({calendar, y >= 1971, Calendar.ISO.valid_date?(y, month, d),
      Calendar.ISO.valid_time?(h, m, s, {value, precision}),
      precision == expected, quantized?(value, precision)})
  end

  defp observe_date(%Date{calendar: calendar, year: y, month: m, day: d}) do
    IO.inspect({calendar, y >= 1971, Calendar.ISO.valid_date?(y, m, d)})
  end

  defp quantized?(0, 0), do: true
  defp quantized?(_value, 0), do: false
  defp quantized?(value, 3), do: rem(value, 1_000) == 0
  defp quantized?(_value, 6), do: true
  defp quantized?(_value, _precision), do: false

  defp show_time(%Time{calendar: calendar, hour: h, minute: m, second: s, microsecond: fraction}) do
    IO.inspect({calendar, h, m, s, fraction})
  end

  defp show_naive(%NaiveDateTime{calendar: calendar, year: y, month: month, day: d,
                      hour: h, minute: m, second: s, microsecond: fraction}) do
    IO.inspect({calendar, y, month, d, h, m, s, fraction})
  end

  defp show_date(%Date{calendar: calendar, year: y, month: m, day: d}) do
    IO.inspect({calendar, y, m, d})
  end
end
