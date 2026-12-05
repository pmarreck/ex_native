defmodule NativeCalendarISOShiftsContract do
  def main do
    date_shifts()
    clock_shifts()
    datetime_shifts()
    errors()
    IO.puts("completed")
  end

  defp date_shifts do
    print(Calendar.ISO.shift_date(2024, 1, 31, %Duration{month: 1}))
    print(Calendar.ISO.shift_date(2024, 1, 31, %Duration{month: 1, day: 1}))
    print(Calendar.ISO.shift_date(2024, 1, 31, %Duration{month: 2}))
    print(Calendar.ISO.shift_date(2024, 3, 31, %Duration{month: -1}))
    print(Calendar.ISO.shift_date(2020, 2, 29, %Duration{year: 1}))
    print(Calendar.ISO.shift_date(2020, 2, 29, %Duration{year: 1, week: 1, day: -7}))
    print(Calendar.ISO.shift_date(0, 1, 31, %Duration{month: -2, week: 2}))
    print(Calendar.ISO.shift_date(-4, 2, 29, %Duration{year: -1}))
    print(Calendar.ISO.shift_date(0, 1, 1, %Duration{day: -1}))
    print(Calendar.ISO.shift_date(2024, 2, 1, %Duration{microsecond: {0, 6}}))

    months = 24_000_000_000_000_000_000_001
    print(Calendar.ISO.shift_date(2024, 1, 31, %Duration{month: months}))
    print(Calendar.ISO.shift_date(2024, 1, 31, %Duration{month: -months}))
  end

  defp clock_shifts do
    print(Calendar.ISO.shift_time(0, 0, 0, {0, 0}, %Duration{hour: -1}))
    print(Calendar.ISO.shift_time(23, 55, 0, {0, 0}, %Duration{minute: 65}))
    print(Calendar.ISO.shift_time(23, 59, 59, {999_999, 6}, %Duration{microsecond: {1, 6}}))
    print(Calendar.ISO.shift_time(0, 0, 0, {0, 0}, %Duration{microsecond: {-1, 6}}))
    print(Calendar.ISO.shift_time(0, 0, 0, {123_000, 3}, %Duration{second: 1, microsecond: {0, 1}}))
    print(Calendar.ISO.shift_time(0, 0, 0, {123_000, 3}, %Duration{microsecond: {1, 1}}))
    print(Calendar.ISO.shift_time(0, 1, 2, {345_000, 3}, %Duration{hour: 1, minute: -60}))
    print(Calendar.ISO.shift_time(0, 1, 2, {345_000, 3}, %Duration{second: -86_400_000_000_000_000_000_003}))
  end

  defp datetime_shifts do
    shift({2024, 1, 31, 23, 59, 59, {999_999, 6}}, %Duration{month: 1, microsecond: {1, 6}})
    shift({2024, 3, 31, 0, 0, 0, {0, 0}}, %Duration{month: -1, second: -1, microsecond: {-1, 6}})
    shift({0, 1, 1, 0, 0, 0, {0, 0}}, %Duration{microsecond: {-1, 6}})
    shift({2020, 2, 29, 6, 30, 0, {120_000, 2}}, %Duration{year: 1, week: 1, day: -6, hour: -30})
    shift({2024, 1, 31, 1, 2, 3, {123_000, 3}}, %Duration{month: 1, microsecond: {0, 0}})
    shift({2024, 1, 31, 1, 2, 3, {123_000, 3}}, %Duration{month: 1, microsecond: {1, 1}})
    shift({2024, 1, 1, 2, 3, 4, {500_000, 3}}, %Duration{day: -1, hour: 24})
    shift({2024, 1, 1, 2, 3, 4, {500_000, 3}}, %Duration{day: 2_000_000_000_000_000_000_001})
  end

  defp shift({year, month, day, hour, minute, second, fraction}, duration) do
    print(Calendar.ISO.shift_naive_datetime(year, month, day, hour, minute, second, fraction, duration))
  end

  defp errors do
    try do
      print(Calendar.ISO.shift_date(2024, 1, 1, %Duration{microsecond: {1, 6}}))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      print(Calendar.ISO.shift_time(0, 0, 0, {0, 0}, %Duration{month: 1}))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end

  defp print(value), do: IO.puts(inspect(value))
end
