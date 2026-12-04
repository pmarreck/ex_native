defmodule NativeDateEraCalendar do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def valid_date?(year, month, day), do: Calendar.ISO.valid_date?(year - 10_000, month, day)

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, microsecond)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, microsecond} = Calendar.ISO.naive_datetime_from_iso_days(days)
    {year + 10_000, month, day, hour, minute, second, microsecond}
  end

  def date_to_string(year, month, day) do
    iso = Calendar.ISO.date_to_string(year - 10_000, month, day)
    <<"Era ", iso::binary>>
  end
end

defmodule NativeDateNoonCalendar do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}

  def date_to_string(year, month, day) do
    iso = Calendar.ISO.date_to_string(year, month, day)
    <<"Noon ", iso::binary>>
  end
end

defmodule NativeDatePredicate do
  def valid_date?(_year, _month, 1), do: :accepted
  def valid_date?(_year, _month, _day), do: nil
end

defmodule NativeDateGregorianContract do
  def main do
    for {year, month, day} <- [{-400, 2, 29}, {-100, 2, 29}, {0, 2, 29},
        {2024, 2, 29}, {2024, 2, 30}, {2024, 0, 2}, {2024, 13, 2}, {2024, 12, 0}] do
      IO.inspect({:iso, year, month, day, date_result(Date.new(year, month, day))})
      IO.inspect({:era, date_result(Date.new(year + 10_000, month, day, NativeDateEraCalendar))})
    end
    IO.inspect({:true_like, date_result(Date.new(2024, 1, 1, NativeDatePredicate))})
    IO.inspect({:false_like, date_result(Date.new(2024, 1, 2, NativeDatePredicate))})

    earlier = Date.new!(-1, 12, 31)
    later = Date.new!(0, 1, 1)
    era = Date.new!(12_024, 2, 29, NativeDateEraCalendar)
    iso = Date.new!(2024, 2, 29)
    wall = %NaiveDateTime{calendar: Calendar.ISO, year: 2024, month: 2, day: 29,
      hour: 23, minute: 59, second: 59, microsecond: {123_456, 6}}
    noon = %Date{calendar: NativeDateNoonCalendar, year: 2024, month: 2, day: 29}
    distant = Date.new!(20_001, 3, 1)

    observe_order(earlier, later)
    observe_order(later, earlier)
    observe_order(era, iso)
    observe_order(wall, iso)
    observe_order(distant, earlier)

    for count <- [0, 1, -1, -366, 146_097, 9_223_372_036_854_775_808] do
      IO.inspect({:add, date_fields(Date.add(iso, count)), date_fields(Date.add(era, count))})
    end

    IO.inspect(Date.to_iso_days(era))
    IO.inspect(Date.to_iso_days(earlier))
    IO.inspect(date_result(Date.convert(wall, Calendar.ISO)))
    IO.inspect(date_result(Date.convert(iso, NativeDateEraCalendar)))
    IO.inspect(date_fields(Date.convert!(era, Calendar.ISO)))
    IO.puts(Date.to_string(era))
    IO.puts(Date.to_string(earlier))
    IO.puts(Calendar.ISO.date_to_string(-19, 3, 6, :basic))
    IO.inspect(Calendar.ISO.shift_days({2024, 3, 1}, -1))

    try do
      Date.new!(2024, 2, 30, NativeDateEraCalendar)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      Date.compare(noon, distant)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      Date.diff(earlier, noon)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      Date.convert!(noon, Calendar.ISO)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      Date.new(2024, 1, 1, NativeMissingDateCalendar)
    rescue
      caught in UndefinedFunctionError -> IO.inspect({caught.module, caught.function, caught.arity})
    end

    IO.puts("completed")
  end

  defp date_result({:ok, date}), do: {:ok, date_fields(date)}
  defp date_result({:error, reason}), do: {:error, reason}

  defp date_fields(date), do: {date.calendar, date.year, date.month, date.day}

  defp observe_order(left, right) do
    IO.inspect({Date.compare(left, right), Date.before?(left, right), Date.after?(left, right), Date.diff(left, right)})
    :ok
  end
end
