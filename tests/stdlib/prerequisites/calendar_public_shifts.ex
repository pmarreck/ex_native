defmodule NativeShiftCalendar do
  def shift_date(year, month, day, %Duration{day: offset}) when is_integer(offset) do
    IO.puts("date callback")
    {year + 1, month, day + offset}
  end

  def shift_time(hour, minute, second, microsecond, %Duration{second: offset}) when is_integer(offset) do
    IO.puts("time callback")
    {hour, minute, second + offset, microsecond}
  end

  def shift_naive_datetime(year, month, day, hour, minute, second, microsecond, %Duration{hour: offset})
      when is_integer(offset) do
    IO.puts("datetime callback")
    {year, month, day, hour + offset, minute, second, microsecond}
  end
end

defmodule NativeShiftDatabase do
  def time_zone_period_from_utc_iso_days({_, {parts, width}}, "Test/Zone") do
    IO.puts(inspect({parts, width}))
    case parts * 24 >= width do
      true -> {:ok, %{utc_offset: 3_600, std_offset: 3_600, zone_abbr: "SUMMER"}}
      false -> {:ok, %{utc_offset: 3_600, std_offset: 0, zone_abbr: "WINTER"}}
    end
  end
end

defmodule NativeShiftRejectingDatabase do
  def time_zone_period_from_utc_iso_days(_days, _zone), do: {:error, :time_zone_not_found}
end

defmodule NativeCalendarPublicShiftsContract do
  def main do
    date_and_time()
    unzoned_and_utc()
    zone_changes()
    scale_errors()
    IO.puts("completed")
  end

  defp date_and_time do
    print_date(Date.shift(%Date{year: 2024, month: 1, day: 31}, [month: 2, month: 1, day: 1]))
    print_date(Date.shift(%Date{year: 0, month: 1, day: 1}, %Duration{day: -1, microsecond: {0, 6}}))
    print_date(Date.shift(%Date{year: 2024, month: 1, day: 1, calendar: NativeShiftCalendar}, day: 2))
    print_time(Time.shift(%Time{hour: 0, minute: 0, second: 0, microsecond: {123_000, 3}},
      %Duration{second: -1, microsecond: {0, 1}}))
    print_time(Time.shift(%Time{hour: 23, minute: 59, second: 59, microsecond: {999_999, 6}}, microsecond: {1, 6}))
    custom = %Time{hour: 0, minute: 0, second: 3, microsecond: {123_000, 3}, calendar: NativeShiftCalendar}
    print_time(Time.shift(custom, second: 2))
  end

  defp unzoned_and_utc do
    wall = %NaiveDateTime{year: 2024, month: 1, day: 31, hour: 23, minute: 59, second: 59,
      microsecond: {999_999, 6}}
    print_wall(NaiveDateTime.shift(wall, month: 1, microsecond: {1, 6}))
    custom = %NaiveDateTime{year: 2024, month: 1, day: 1, hour: 0, minute: 0, second: 3,
      microsecond: {123_000, 3}, calendar: NativeShiftCalendar}
    print_wall(NaiveDateTime.shift(custom, %Duration{hour: 2}))
    print_zoned(DateTime.shift(utc_datetime(1, 31, {23, 59, 59}, {999_999, 6}), month: 1, microsecond: {1, 6}))

    utc = %{utc_datetime(1, 1, {0, 0, 3}, {123_000, 3}) | calendar: NativeShiftCalendar, zone_abbr: "CUSTOM", utc_offset: 20}
    print_zoned(DateTime.shift(utc, %Duration{hour: 2}, NativeShiftRejectingDatabase))
  end

  defp zone_changes do
    datetime = %{utc_datetime(3, 31, {1, 0, 0}, {120_000, 3}) | time_zone: "Test/Zone", zone_abbr: "WINTER", utc_offset: 3_600}
    print_zoned(DateTime.shift(datetime, %Duration{hour: 1}, NativeShiftDatabase))

    previous = Calendar.get_time_zone_database()
    Calendar.put_time_zone_database(NativeShiftDatabase)
    print_zoned(DateTime.shift(datetime, minute: 30))
    Calendar.put_time_zone_database(previous)

    try do
      print_zoned(DateTime.shift(datetime, %Duration{hour: 1, second: 3}, NativeShiftRejectingDatabase))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end

  defp scale_errors do
    date = %Date{year: 2024, month: 1, day: 31}
    time = %Time{hour: 0, minute: 0, second: 0}

    try do
      print_date(Date.shift(date, [hour: 0]))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      print_date(Date.shift(date, [months: 1]))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      print_time(Time.shift(time, [day: 0]))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      print_time(Time.shift(time, [microsecond: {100, 7}]))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      print_time(Time.shift(time, %Duration{hour: 1.5}))
    rescue
      error in ArithmeticError -> IO.puts(Exception.message(error))
    end
  end

  defp utc_datetime(month, day, {hour, minute, second}, fraction) do
    %DateTime{year: 2024, month: month, day: day, hour: hour, minute: minute, second: second,
      microsecond: fraction, time_zone: "Etc/UTC", zone_abbr: "UTC", utc_offset: 0, std_offset: 0}
  end

  defp print_date(date), do: IO.puts(inspect({date.calendar, date.year, date.month, date.day}))

  defp print_time(time), do: IO.puts(inspect({time.calendar, time.hour, time.minute, time.second, time.microsecond}))

  defp print_wall(value) do
    IO.puts(inspect({value.calendar, value.year, value.month, value.day, value.hour, value.minute,
      value.second, value.microsecond}))
  end

  defp print_zoned(value) do
    print_wall(value)
    IO.puts(inspect({value.time_zone, value.zone_abbr, value.utc_offset, value.std_offset}))
  end
end
