defmodule NativeRangeCalendar do
  def date_to_string(year, month, day), do: Calendar.ISO.date_to_string(year, month, day)

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, microsecond)
  end

  def naive_datetime_from_iso_days(iso_days) do
    {year, month, day, hour, minute, second, microsecond} = Calendar.ISO.naive_datetime_from_iso_days(iso_days)
    {year + 10_000, month, day, hour, minute, second, microsecond}
  end
end

defmodule NativeCalendarDateRangeContract do
  def main do
    first = date(2024, 2, 25)
    last = date(2024, 3, 9)
    ascending = Date.range(first, last)
    stepped = Date.range(first, last, 2)
    descending = Date.range(last, first, -2)
    empty = Date.range(last, first, 2)

    IO.puts(inspect(ascending))
    IO.puts(inspect(descending))
    IO.puts(inspect({Enum.count(ascending), Enum.count(stepped), Enum.count(descending), Enum.count(empty)}))
    IO.puts(inspect({Enum.member?(stepped, date(2024, 2, 29)), Enum.member?(stepped, date(2024, 2, 28))}))
    IO.puts(inspect(Enum.member?(stepped, %{first | calendar: NativeRangeCalendar})))
    IO.puts(inspect(Enum.member?(empty, last)))
    print_dates(Enum.take(ascending, 3))
    print_dates(Enum.take(descending, 3))
    print_dates(Enum.take(empty, -1))
    print_dates(Enum.slice(stepped, -3, 4))
    print_dates(Enum.slice(stepped, Range.new(0, 4, 2)))
    print_dates(Enum.slice(descending, Range.new(0, 4, 2)))

    {:ok, count, slice} = Enumerable.slice(stepped)
    IO.puts(inspect(count))
    print_dates(slice.(0, 3, 3))
    reduction(stepped)

    custom = Date.range(%{first | year: 12_024, calendar: NativeRangeCalendar},
      %{last | year: 12_024, calendar: NativeRangeCalendar}, 3)
    print_dates(Enum.take(custom, 3))
    IO.puts(inspect(custom.first.calendar))
    IO.puts(Inspect.Date.Range.inspect(custom, %Inspect.Opts{}))
    IO.puts(inspect(custom))
    IO.puts(inspect(Enum.count(Date.range(first, date(2_000_000_000_000_000_002_024, 2, 25), 1))))

    legacy = Map.delete(ascending, :step)
    IO.puts(inspect({Enum.count(legacy), Enum.member?(legacy, first)}))
    print_dates(Enum.take(legacy, 2))
    errors(first, last)
    IO.puts("completed")
  end

  def descending_warning do
    first = date(2024, 2, 25)
    last = date(2024, 3, 9)
    range = Date.range(last, first)
    IO.puts(inspect(range.step))
    print_dates(Enum.take(range, 2))
    IO.puts("completed")
  end

  defp reduction(range) do
    {:suspended, [first], continuation} = Enumerable.reduce(range, {:cont, []}, &suspend/2)
    {:suspended, [second, ^first], continuation} = continuation.({:cont, [first]})
    second_fields = date_fields(second)
    {:halted, [^second_fields]} = continuation.({:halt, [second_fields]})
    print_dates([first, second])
  end

  defp suspend(date, values), do: {:suspend, [date | values]}

  defp errors(first, last) do
    try do
      IO.puts(inspect(Date.range(first, last, 0)))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      IO.puts(inspect(Date.range(first, %{last | calendar: NativeRangeCalendar})))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end

  defp date(year, month, day), do: %Date{year: year, month: month, day: day}
  defp print_dates(dates), do: IO.puts(inspect(Enum.map(dates, &date_fields/1)))
  defp date_fields(date), do: {date.year, date.month, date.day}
end
