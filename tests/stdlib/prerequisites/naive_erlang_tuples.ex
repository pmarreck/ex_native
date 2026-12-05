defmodule NativeNaiveTupleEra do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def valid_date?(year, month, day), do: Calendar.ISO.valid_date?(year - 10_000, month, day)
  def valid_time?(hour, minute, second, fraction), do: Calendar.ISO.valid_time?(hour, minute, second, fraction)

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, fraction) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 10_000, month, day, hour, minute, second, fraction)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, fraction} = Calendar.ISO.naive_datetime_from_iso_days(days)
    {year + 10_000, month, day, hour, minute, second, fraction}
  end
end

defmodule NativeNaiveTupleNoon do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}
end

defmodule NativeNaiveTuplePolicy do
  def valid_date?(_year, _month, day) when day == 0, do: nil
  def valid_date?(_year, _month, day) when day == 1, do: true
  def valid_date?(_year, _month, _day), do: :approved

  def valid_time?(_hour, _minute, second, _fraction) when second == 0, do: nil
  def valid_time?(_hour, _minute, second, _fraction) when second == 1, do: true
  def valid_time?(_hour, _minute, second, _fraction) when second == 2, do: false
  def valid_time?(_hour, _minute, _second, _fraction), do: {:approved, 17}
end

defmodule NativeNaiveTupleRejectDate do
  def valid_date?(_year, _month, _day), do: false
end

defmodule NativeNaiveTupleMissingTime do
  def valid_date?(_year, _month, _day), do: true
end

defmodule NativeNaiveErlangTuplesContract do
  def main do
    normal_constructors()
    struct_constructors()
    custom_validation()
    tuple_conversions()
    invalid_inputs()
    IO.puts("completed")
  end

  defp normal_constructors do
    observe(NaiveDateTime.new(2000, 2, 29, 0, 0, 0))
    observe_value(NaiveDateTime.new!(-400, 2, 29, 23, 59, 59))
    observe_value(NaiveDateTime.new!(0, 2, 29, 0, 0, 0, 20_001))
    observe_value(NaiveDateTime.new!(12_024, 2, 29, 23, 59, 59, {1234, 2}, NativeNaiveTupleEra))

    for {year, month, day, hour, minute, second, fraction} <- [
          {0, 2, 29, 0, 0, 0, 0},
          {2000, 13, 1, 24, 60, 60, 1_000_000},
          {-100, 2, 29, 0, 0, 0, {0, 0}},
          {2000, 2, 29, 23, 59, 60, {0, 0}},
          {2000, 2, 29, 23, 59, 59, {1_000_000, 6}},
          {2000, 2, 29, 23, 59, 59, {5, 7}},
          {2000, 2, 29, 23, 59, 59, {5000, 3}}
        ] do
      observe(NaiveDateTime.new(year, month, day, hour, minute, second, fraction))
      observe(NaiveDateTime.new(year + 10_000, month, day, hour, minute, second, fraction, NativeNaiveTupleEra))
    end
  end

  defp struct_constructors do
    date = %Date{calendar: NativeNaiveTupleShapeOnly, year: 2001, month: 13, day: 31}
    time = %Time{calendar: NativeNaiveTupleShapeOnly, hour: 29, minute: 0, second: 3, microsecond: {789, 4}}
    iso_time = %Time{calendar: Calendar.ISO, hour: 29, minute: 0, second: 3, microsecond: {789, 4}}
    {:ok, joined} = NaiveDateTime.new(date, time)
    observe_value(joined)
    observe_value(NaiveDateTime.new!(date, time))

    try do
      NaiveDateTime.new(date, iso_time)
    rescue
      FunctionClauseError -> IO.puts("different calendars for new")
    end

    try do
      NaiveDateTime.new!(date, iso_time)
    rescue
      FunctionClauseError -> IO.puts("different calendars for new!")
    end
  end

  defp custom_validation do
    observe(NaiveDateTime.new(0, 0, 0, 24, 59, 59, {0, 0}, NativeNaiveTupleRejectDate))
    observe(NaiveDateTime.new(0, 0, 1, 24, 59, 2, 13, NativeNaiveTuplePolicy))
    observe(NaiveDateTime.new(0, 0, 1, 24, 59, 1, 13, NativeNaiveTuplePolicy))
    observe(NaiveDateTime.new(0, 0, 1, 24, 59, 1, :supplied, NativeNaiveTuplePolicy))

    for {day, second} <- [{0, 1}, {2, 1}, {1, 0}, {1, 59}] do
      try do
        observe(NaiveDateTime.new(0, 0, day, 24, 59, second, 13, NativeNaiveTuplePolicy))
      rescue
        error in ArgumentError -> IO.puts(error.message)
      end
    end

    try do
      NaiveDateTime.new(0, 0, 1, 24, 59, 59, {0, 0}, NativeNaiveTupleMissingTime)
    rescue
      error in UndefinedFunctionError -> IO.inspect({error.module, error.function, error.arity})
    end
  end

  defp tuple_conversions do
    observe(NaiveDateTime.from_erl({{2000, 2, 29}, {12, 34, 56}}))
    observe_value(NaiveDateTime.from_erl!({{0, 1, 1}, {0, 0, 0}}))
    observe_value(NaiveDateTime.from_erl!({{-400, 2, 29}, {23, 59, 59}}, {5000, 3}))
    observe_value(NaiveDateTime.from_erl!({{2024, 2, 29}, {0, 0, 0}}, 5000, NativeNaiveTupleEra))

    for pair <- [{{2000, 2, 29}, {12, 0, 0}}, {{-100, 2, 29}, {23, 59, 60}},
                  {{2000, 2, 29}, {24, 0, 0}}, {{0, 2, 29}, {10, 59, 59}}] do
      observe(NaiveDateTime.from_erl(pair, {8000, 3}))
      observe(NaiveDateTime.from_erl(pair, 8000, NativeNaiveTupleEra))
      observe(NaiveDateTime.from_erl(pair, {8000, 3}, NativeNaiveTupleNoon))
    end

    for calendar <- [Calendar.ISO, NativeNaiveTupleEra] do
      value = NaiveDateTime.from_erl!({{2024, 2, 29}, {23, 59, 59}}, {999_999, 6}, calendar)
      IO.inspect(NaiveDateTime.to_erl(value))
    end

    map = %{calendar: Calendar.ISO, year: 2000, month: 2, day: 29,
      hour: 7, minute: 8, second: 9, microsecond: {999_999, 6}}
    IO.inspect(NaiveDateTime.to_erl(map))

    zoned = %DateTime{calendar: Calendar.ISO, year: 2000, month: 2, day: 29,
      hour: 7, minute: 8, second: 9, microsecond: {999_999, 6},
      time_zone: "Example/East", zone_abbr: "E", utc_offset: 3600, std_offset: 0}
    IO.inspect(NaiveDateTime.to_erl(zoned))
  end

  defp invalid_inputs do
    try do
      NaiveDateTime.new!(2024, 2, 30, 24, 60, 60)
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    try do
      NaiveDateTime.new!(2024, 2, 29, 24, 0, 0, 5000)
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    try do
      NaiveDateTime.from_erl!({{2000, 2, 29}, {23, 59, 60}})
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end

    try do
      NaiveDateTime.from_erl!({{2000, 2, 29}, {23, 59, 59}}, {0, 0}, NativeNaiveTupleNoon)
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end
  end

  defp observe({:ok, value}), do: observe_value(value)
  defp observe({:error, reason}), do: IO.inspect({:error, reason})

  defp observe_value(%NaiveDateTime{calendar: calendar, year: year, month: month, day: day,
                          hour: hour, minute: minute, second: second, microsecond: microsecond}) do
    IO.inspect({:ok, calendar, year, month, day, hour, minute, second, microsecond})
  end
end
