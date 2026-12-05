defmodule NativeTupleClock do
  def valid_time?(hour, minute, second, fraction), do: Calendar.ISO.valid_time?(hour - 1, minute, second, fraction)

  def time_to_day_fraction(hour, minute, second, fraction) do
    Calendar.ISO.time_to_day_fraction(hour - 1, minute, second, fraction)
  end

  def time_from_day_fraction(fraction) do
    {hour, minute, second, microsecond} = Calendar.ISO.time_from_day_fraction(fraction)
    {hour + 1, minute, second, microsecond}
  end

  def time_to_string(hour, minute, second, fraction) do
    value = Calendar.ISO.time_to_string(hour - 1, minute, second, fraction)
    <<"Shifted ", value::binary>>
  end
end

defmodule NativeTupleUnexpectedValidator do
  def valid_time?(_hour, _minute, _second, _fraction), do: :unexpected
end

defmodule NativeTupleDate do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, fraction) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, fraction)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, fraction} = Calendar.ISO.naive_datetime_from_iso_days(days)
    {year + 10_000, month, day, hour, minute, second, fraction}
  end
end

defmodule NativeTupleNoon do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}
end

defmodule NativeCalendarErlangTuplesContract do
  def main do
    date_tuples()
    time_values()
    time_tuples()
    errors()
    IO.puts("completed")
  end

  defp date_tuples do
    for date <- [{0, 2, 29}, {-100, 2, 29}, {2024, 2, 29}, {2024, 2, 30}, {2024, 13, 1},
                {12_345, 12, 31}, {-400, 12, 1}] do
      observe_date(Date.from_erl(date))
      observe_date(Date.from_erl(date, NativeTupleDate))
      observe_date(Date.from_erl(date, NativeTupleNoon))
    end
    observe_date_value(Date.from_erl!({0, 2, 29}))
    observe_date_value(Date.from_erl!({2024, 2, 29}, NativeTupleDate))
  end

  defp time_values do
    observe_time(Time.new(23, 59, 59))
    observe_time(Time.new(23, 59, 59, 5000))
    observe_time(Time.new(24, 59, 59, {5000, 3}, NativeTupleClock))
    observe_time(Time.new(0, 59, 59, {5000, 3}, NativeTupleClock))
    observe_time_value(Time.new!(23, 59, 59))
    observe_time_value(Time.new!(23, 59, 59, 0))
    observe_time_value(Time.new!(24, 59, 59, {5000, 3}, NativeTupleClock))

    for {h, m, s, fraction} <- [{0, 0, 0, {0, 0}}, {23, 59, 59, {999_999, 6}}, {24, 0, 0, {0, 0}},
          {-1, 0, 0, {0, 0}}, {0, 60, 0, {0, 0}}, {0, 0, 60, {0, 0}}, {0, 0, 0, {-1, 0}},
          {0, 0, 0, {1_000_000, 6}}, {0, 0, 0, {0, -1}}, {0, 0, 0, {0, 7}}] do
      IO.inspect({Calendar.ISO.valid_time?(h, m, s, fraction), NativeTupleClock.valid_time?(h, m, s, fraction)})
      observe_time(Time.new(h, m, s, fraction, Calendar.ISO))
    end
  end

  defp time_tuples do
    for time <- [{23, 30, 15}, {24, 30, 15}, {0, 0, 0}, {16, 2, 60}] do
      observe_time(Time.from_erl(time))
      observe_time(Time.from_erl(time, {5000, 3}))
      observe_time(Time.from_erl(time, 5000, NativeTupleClock))
    end

    observe_time_value(Time.from_erl!({23, 30, 15}))
    observe_time_value(Time.from_erl!({23, 30, 15}, {5000, 3}))
    observe_time_value(Time.from_erl!({23, 30, 15}, 5000, NativeTupleClock))
    wall = %{calendar: Calendar.ISO, hour: 5, minute: 6, second: 7, microsecond: {0, 0}}
    IO.puts(Time.to_string(wall))
    IO.inspect(Time.to_erl(wall))
  end

  defp errors do
    try do
      Date.from_erl!({2000, 13, 1})
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    try do
      Date.from_erl!({2000, 1, 2}, NativeTupleNoon)
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    try do
      Time.from_erl!({24, 30, 15}, {5000, 3}, NativeTupleClock)
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    try do
      Time.new!(0, 0, 60)
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    try do
      Time.new(0, 0, 0, {0, 0}, NativeTupleUnexpectedValidator)
    rescue
      CaseClauseError -> IO.puts("invalid validator result")
    end

    try do
      Time.new(0, 0, 0, {0, 0}, NativeTupleMissing)
    rescue
      error in UndefinedFunctionError -> IO.inspect({error.module, error.function, error.arity})
    end
  end

  defp observe_date({:ok, date}), do: observe_date_value(date)
  defp observe_date({:error, reason}), do: IO.inspect({:error, reason})

  defp observe_date_value(%Date{} = date) do
    IO.inspect({:ok, date.calendar, date.year, date.month, date.day, Date.to_erl(date)})
  end

  defp observe_time({:ok, time}), do: observe_time_value(time)
  defp observe_time({:error, reason}), do: IO.inspect({:error, reason})

  defp observe_time_value(%Time{} = time) do
    IO.inspect({:ok, time.calendar, time.hour, time.minute, time.second, time.microsecond})
    IO.puts(Time.to_string(time))
    IO.inspect(Time.to_erl(time))
  end

end
