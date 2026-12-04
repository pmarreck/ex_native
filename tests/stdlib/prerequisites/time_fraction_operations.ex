defmodule NativeQuarterSecondClock do
  def time_to_day_fraction(hour, minute, second, microsecond) do
    {parts, _} = Calendar.ISO.time_to_day_fraction(hour, minute, second, microsecond)
    raw = {0, {div(parts, 250_000), 345_600}}
    {_, fraction} = Calendar.ISO.add_day_fraction_to_iso_days(raw, 7_200, 86_400)
    IO.inspect({:fraction, fraction})
    fraction
  end

  def time_from_day_fraction(fraction) do
    IO.inspect({:from, fraction})
    {_, shifted} = Calendar.ISO.add_day_fraction_to_iso_days({0, fraction}, -7_200, 86_400)
    Calendar.ISO.time_from_day_fraction(shifted)
  end
end

defmodule NativeTimeFractionOperationsContract do
  def main do
    iso = %Time{calendar: Calendar.ISO, hour: 4, minute: 0, second: 0, microsecond: {250_000, 2}}
    just_later = %{calendar: Calendar.ISO, hour: 4, minute: 0, second: 0, microsecond: {500_000, 1}}
    same_time = %NaiveDateTime{
      calendar: Calendar.ISO, year: 2024, month: 2, day: 29,
      hour: 4, minute: 0, second: 0, microsecond: {250_000, 6}
    }
    alternate = %Time{
      calendar: NativeQuarterSecondClock, hour: 2, minute: 0, second: 0, microsecond: {250_000, 2}
    }
    alt_later = %{calendar: NativeQuarterSecondClock, hour: 2, minute: 0, second: 0,
      microsecond: {500_000, 1}}
    no_callback = %{calendar: NativeMissingClock, hour: 3, minute: 15, second: 30,
      microsecond: {120_000, 2}}

    compare(iso, just_later)
    compare(just_later, iso)
    compare(iso, same_time)
    compare(iso, alternate)
    compare(iso, alt_later)
    compare(alternate, alt_later)
    compare(no_callback, no_callback)

    IO.inspect({:default_diff, Time.diff(just_later, iso), Time.diff(iso, just_later)})
    for unit <- [:hour, :minute, :second, :millisecond, :microsecond, :nanosecond, :native, 3, 1_000_003] do
      IO.inspect({:iso, unit, Time.diff(iso, just_later, unit), Time.diff(just_later, iso, unit)})
      IO.inspect({:mixed, unit, Time.diff(iso, alt_later, unit), Time.diff(alt_later, iso, unit)})
    end

    IO.inspect({:same_calendar, fields(Time.convert!(no_callback, NativeMissingClock))})
    {:ok, converted_map} = Time.convert(just_later, Calendar.ISO)
    IO.inspect({:map_to_time, fields(converted_map)})
    {:ok, converted} = Time.convert(iso, NativeQuarterSecondClock)
    IO.inspect({:converted, fields(converted)})
    IO.inspect({:restored, fields(Time.convert!(converted, Calendar.ISO))})

    IO.inspect({:seconds, Time.to_seconds_after_midnight(iso)})
    IO.inspect({:seconds, Time.to_seconds_after_midnight(same_time)})
    IO.inspect({:seconds, Time.to_seconds_after_midnight(alternate)})
    IO.inspect({:midnight, fields(Time.from_seconds_after_midnight(-1))})
    IO.inspect({:midnight, fields(Time.from_seconds_after_midnight(86_400, {123_000, 3}))})
    IO.inspect({:midnight, fields(Time.from_seconds_after_midnight(-9_223_372_036_854_775_808, {0, 0}))})
    IO.inspect({:midnight, fields(Time.from_seconds_after_midnight(900, {123_456, 6}, NativeQuarterSecondClock))})

    try do
      Time.convert!(iso, NativeMissingClock)
    rescue
      caught in UndefinedFunctionError -> observe_undefined(caught)
    end

    try do
      Time.to_seconds_after_midnight(no_callback)
    rescue
      caught in UndefinedFunctionError -> observe_undefined(caught)
    end

    try do
      raw_undef()
    rescue
      caught in UndefinedFunctionError -> observe_undefined(caught)
    end

    for unit <- [:bad_unit, 0, -1] do
      try do
        Time.diff(iso, just_later, unit)
      rescue
        caught in ArgumentError -> IO.puts(caught.message)
      end
    end

    try do
      Time.diff(iso, alternate, 0)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    IO.puts("completed")
  end

  defp compare(left, right) do
    IO.inspect({Time.compare(left, right), Time.before?(left, right), Time.after?(left, right)})
    :ok
  end

  defp fields(time) do
    {time.calendar, time.hour, time.minute, time.second, time.microsecond}
  end

  defp raw_undef, do: :erlang.error(:undef)

  defp observe_undefined(caught) do
    IO.inspect({caught.module, caught.function, caught.arity, caught.message, caught.reason, caught.__exception__})
    :ok
  end
end
