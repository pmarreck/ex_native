defmodule NativeCalendarStrftimeContract do
  def main do
    date = %Date{year: 2019, month: 8, day: 26}
    time = %Time{hour: 13, minute: 52, second: 6, microsecond: {48_531, 6}}
    wall = %NaiveDateTime{year: date.year, month: date.month, day: date.day,
      hour: time.hour, minute: time.minute, second: time.second, microsecond: time.microsecond}
    zoned = %DateTime{year: date.year, month: date.month, day: date.day,
      hour: time.hour, minute: time.minute, second: time.second, microsecond: time.microsecond,
      time_zone: "Test/Zone", zone_abbr: "WEST", utc_offset: -12_600, std_offset: 0}

    IO.puts(Calendar.strftime(date, "%a|%A|%b|%B|%d|%j|%m|%q|%u|%x|%y|%Y"))
    IO.puts(Calendar.strftime(time, "%H|%I|%M|%p|%P|%S|%X|%f|%z|%Z"))
    IO.puts(Calendar.strftime(wall, "%c|%s|%z|%Z|%%"))
    IO.puts(Calendar.strftime(zoned, "%c|%s|%z|%Z|%%"))
    IO.puts(Calendar.strftime(%{month: 8, day: 2}, "%m-%d"))
    IO.puts(Calendar.strftime(%{date | year: -12}, "%y|%Y|%_8Y"))
    IO.puts(Calendar.strftime(%{time | hour: 0, microsecond: {0, 0}}, "%I|%p|%P|%f"))
    IO.puts(Calendar.strftime(%{time | hour: 12, microsecond: {48_000, 3}}, "%I|%p|%f|%5f|%0f"))
    IO.puts(Calendar.strftime(date, "d: %5d|%_5d|%-5d|%05d, A: %9A|%09A"))
    IO.puts(Calendar.strftime(zoned, "%_6z|%-z|%_8Z|%4%"))
    IO.puts(byte_size(Calendar.strftime(date, "%1024d")))
    IO.puts(Calendar.strftime(wall, "%25c", preferred_datetime: "%H:%M:%S %x", preferred_date: "%d-%m-%y"))
    callbacks(wall)
    errors(date, wall)
    clause_errors(wall)
    mixed_clause(:native, 7)
    mixed_clause(:raised, :allowed)
    mixed_clause(:native, :allowed)
    IO.puts(FunctionClauseError.message(%FunctionClauseError{}))
    IO.puts("completed")
  end

  defp callbacks(wall) do
    IO.puts(Calendar.strftime(wall, "%A|%B|%b|%P", day_of_week_names: &day/2,
      month_names: &month/1, abbreviated_month_names: &month/1, am_pm_names: &period/2))

    IO.puts(Calendar.strftime(wall, "%x|%X", %{preferred_date: "%Y!", preferred_time: "%_3H:%M"}))
    IO.puts(Calendar.strftime(wall, "%x", preferred_date: "%Y!", preferred_date: "%m!"))
  end

  defp day(day, %{hour: hour}) do
    IO.puts(inspect({:day, day, hour}))
    "星期一"
  end

  defp month(month) do
    IO.puts(inspect({:month, month}))
    "серпень"
  end

  defp period(period, %{minute: minute}) do
    IO.puts(inspect({period, minute}))
    "午後"
  end

  defp errors(date, wall) do
    observe(fn -> Calendar.strftime(date, "%1025d") end)
    observe(fn -> Calendar.strftime(date, "%") end)
    observe(fn -> Calendar.strftime(date, "%👩‍🔬") end)
    observe(fn -> Calendar.strftime(date, "%A", custom: true) end)
    observe(fn -> Calendar.strftime(date, "%B", month_names: :invalid) end)
    observe(fn -> Calendar.strftime(date, "%B", month_names: &NaiveDateTime.diff/3) end)
    observe(fn -> Calendar.strftime(wall, "%c", preferred_datetime: "%c") end)
    observe(fn -> Calendar.strftime(wall, "%x", preferred_date: "%x") end)
    observe(fn -> Calendar.strftime(wall, "%X", preferred_time: "%X") end)
  end

  defp observe(operation) do
    IO.puts(operation.())
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  defp clause_errors(wall) do
    observe_clause_error(fn -> Calendar.strftime(wall, "%p", am_pm_names: &bad_period/1) end)
    observe_clause_error(fn -> Calendar.strftime(wall, "%P", am_pm_names: &bad_period/2) end)
    observe_clause_error(fn -> Calendar.strftime(wall, "%x", preferred_date: :invalid) end)
  end

  defp bad_period(_), do: 7
  defp bad_period(_, _), do: [65]

  defp observe_clause_error(operation) do
    IO.puts(operation.())
  rescue
    error in FunctionClauseError ->
      IO.inspect({error.module, error.function, error.arity})
      IO.puts(Exception.message(error))
  end

  defp mixed_clause(mode, input) do
    case mode do
      :native -> requires_atom(input)
      :raised -> :erlang.error(%FunctionClauseError{module: Calendar, function: :parse, arity: 4})
    end
  rescue
    error in FunctionClauseError ->
      IO.inspect({error.module, error.function, error.arity, error.args})
      IO.puts(Exception.message(error))
  end

  defp requires_atom(value) when is_atom(value), do: value
end
