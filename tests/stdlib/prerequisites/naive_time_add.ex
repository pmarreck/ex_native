defmodule NativeArithmeticCalendar do
  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    {days, {parts, _}} =
      Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, microsecond)

    {days, {div(parts, 500_000), 172_800}}
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, microsecond} =
      Calendar.ISO.naive_datetime_from_iso_days(days)

    {year + 10_000, month, day, hour, minute, second, microsecond}
  end
end

defmodule NativeNaiveTimeAddContract do
  def main do
    clock = %{calendar: Calendar.ISO, hour: 0, minute: 0, second: 0, microsecond: {0, 2}}
    alternate_clock = %Time{
      calendar: NativeArithmeticCalendar, hour: 23, minute: 59, second: 59, microsecond: {500_000, 1}
    }

    wall = %{calendar: Calendar.ISO, year: 2024, month: 3, day: 1, hour: 0,
      minute: 0, second: 0, microsecond: {0, 3}}
    alternate_wall = %NaiveDateTime{
      calendar: NativeArithmeticCalendar, year: 12_024, month: 3, day: 1, hour: 0,
      minute: 0, second: 0, microsecond: {500_000, 1}
    }

    IO.inspect(time_fields(Time.add(clock, -1)))
    IO.inspect(time_fields(Time.add(alternate_clock, 1)))
    IO.inspect(date_time_fields(NaiveDateTime.add(wall, -1)))
    IO.inspect(date_time_fields(NaiveDateTime.add(alternate_wall, -1)))

    for {amount, unit} <- [
          {-1, :nanosecond}, {1, :nanosecond}, {-1, :microsecond}, {1, :millisecond},
          {0, :second}, {-1, :minute}, {-25, :hour}, {4, 3}, {6, 1_000_003},
          {9_223_372_036_854_775_807, :second}
        ] do
      IO.inspect({:clock, amount, unit, time_fields(Time.add(clock, amount, unit))})
      IO.inspect({:alternate_clock, amount, unit, time_fields(Time.add(alternate_clock, amount, unit))})
      IO.inspect({:wall, amount, unit, date_time_fields(NaiveDateTime.add(wall, amount, unit))})
      IO.inspect({:alternate_wall, amount, unit, date_time_fields(NaiveDateTime.add(alternate_wall, amount, unit))})
    end

    IO.inspect(date_time_fields(NaiveDateTime.add(wall, -1, :day)))
    IO.inspect(date_time_fields(NaiveDateTime.add(alternate_wall, -366, :day)))

    for unit <- [:native, :day, 0, -5, "second"] do
      try do
        Time.add(clock, 1, unit)
      rescue
        caught in ArgumentError -> IO.puts(caught.message)
      end
    end

    for unit <- [:native, 0, -5, "second"] do
      try do
        NaiveDateTime.add(wall, 1, unit)
      rescue
        caught in ArgumentError -> IO.puts(caught.message)
      end
    end

    IO.puts("completed")
  end

  defp time_fields(value) do
    {value.calendar, value.hour, value.minute, value.second, value.microsecond}
  end

  defp date_time_fields(value) do
    {{value.year, value.month, value.day}, time_fields(value)}
  end
end
