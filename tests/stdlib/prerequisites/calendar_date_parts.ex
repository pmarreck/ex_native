defmodule NativeDatePartsCalendar do
  def day_of_week(_year, _month, day, :narrow), do: {rem(day, 5) + 2, 2, 6}
  def day_of_week(_year, _month, _day, :default), do: {4, 2, 6}
  def day_of_year(_year, month, day), do: 50 * (month - 1) + day
  def quarter_of_year(_, _, _), do: 5
  def year_of_era(year, _, _), do: {year + 1000, 3}
  def day_of_era(_, month, day), do: {day_of_year(0, month, day), 3}
  def days_in_month(_year, _month), do: 30
  def months_in_year(_year), do: 15
  def leap_year?(_year), do: true

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, fraction) do
    Calendar.ISO.naive_datetime_to_iso_days(year, month, day, hour, minute, second, fraction)
  end

  def naive_datetime_from_iso_days(days), do: Calendar.ISO.naive_datetime_from_iso_days(days)
end

defmodule NativeCalendarDatePartsContract do
  def main do
    for {year, month, day} <- [
          {-10_001, 12, 31}, {-400, 2, 29}, {-1, 1, 1}, {0, 12, 31}, {1, 1, 1},
          {1600, 2, 29}, {1900, 3, 1}, {2000, 2, 29}, {2020, 7, 11}, {10_001, 12, 31}
        ] do
      date = %{calendar: Calendar.ISO, year: year, month: month, day: day}
      IO.inspect({{year, month, day}, Calendar.ISO.day_of_week(year, month, day, :default),
        Calendar.ISO.day_of_year(year, month, day), Calendar.ISO.quarter_of_year(year, month, day),
        Calendar.ISO.year_of_era(year), Calendar.ISO.year_of_era(year, month, day),
        Calendar.ISO.day_of_era(year, month, day), Calendar.ISO.days_in_month(year, month),
        Calendar.ISO.months_in_year(year), Calendar.ISO.leap_year?(year)})
      observe(date)
    end

    date = %{calendar: Calendar.ISO, year: 2024, month: 1, day: 7}
    for starting_on <- [:default, :monday, :tuesday, :wednesday, :thursday, :friday, :saturday, :sunday] do
      observe_week(date, starting_on)
    end

    custom = %Date{calendar: NativeDatePartsCalendar, year: 2024, month: 2, day: 12}
    observe(custom)
    observe_week(custom, :narrow)
    observe_week(%{custom | day: 10}, :narrow)
    observe_week(%{custom | day: 14}, :narrow)

    IO.inspect({:quarter_uses_field_ranges, Calendar.ISO.quarter_of_year(2024, 2, 31)})
    IO.inspect({:year_ignores_month_and_day, Calendar.ISO.year_of_era(0, :ignored, :ignored)})
    invalid_day()
    invalid_weekday()
    missing_callback(%{calendar: NativeMissingDatePartsCalendar, year: 2024})
    IO.puts("completed")
  end

  defp observe(date) do
    IO.inspect({Date.day_of_week(date), Date.day_of_year(date), Date.quarter_of_year(date),
      Date.year_of_era(date), Date.day_of_era(date), Date.days_in_month(date),
      Date.months_in_year(date), Date.leap_year?(date)})
    IO.inspect({fields(Date.beginning_of_month(date)), fields(Date.end_of_month(date)),
      fields(Date.beginning_of_week(date)), fields(Date.end_of_week(date))})
  end

  defp observe_week(date, starting_on) do
    IO.inspect({starting_on, Date.day_of_week(date, starting_on),
      fields(Date.beginning_of_week(date, starting_on)), fields(Date.end_of_week(date, starting_on))})
  end

  defp fields(%Date{calendar: calendar, year: year, month: month, day: day}),
    do: {calendar, year, month, day}

  defp invalid_day do
    Calendar.ISO.day_of_year(2100, 2, 29)
  rescue
    error in ArgumentError -> IO.puts(error.message)
  end

  defp invalid_weekday do
    Date.day_of_week(%{calendar: Calendar.ISO, year: 2024, month: 1, day: 1}, :unknown)
  rescue
    FunctionClauseError -> IO.puts("invalid weekday")
  end

  defp missing_callback(date) do
    Date.months_in_year(date)
  rescue
    error in UndefinedFunctionError ->
      IO.inspect({error.module, error.function, error.arity})
  end
end
