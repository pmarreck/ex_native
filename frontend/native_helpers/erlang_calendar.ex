defmodule ExNative.Std.Erlang.Calendar do
  @moduledoc false

  def is_leap_year(year) when is_integer(year) and year >= 0,
    do: Calendar.ISO.leap_year?(year)

  def last_day_of_the_month(year, month)
      when is_integer(year) and year >= 0 and is_integer(month) and month >= 1 and month <= 12,
      do: Calendar.ISO.days_in_month(year, month)

  def valid_date({year, month, day}), do: valid_date(year, month, day)

  def valid_date(year, month, day) when is_integer(year) and is_integer(month) and is_integer(day),
    do: year >= 0 and Calendar.ISO.valid_date?(year, month, day)

  def date_to_gregorian_days({year, month, day}), do: date_to_gregorian_days(year, month, day)

  def date_to_gregorian_days(year, month, day) when is_integer(day) and day > 0 do
    if day <= last_day_of_the_month(year, month) do
      Calendar.ISO.date_to_iso_days(year, month, day)
    else
      :erlang.error(:if_clause)
    end
  end

  def gregorian_days_to_date(days) when is_integer(days) and days >= 0,
    do: Calendar.ISO.date_from_iso_days(days)

  def day_of_the_week({year, month, day}), do: day_of_the_week(year, month, day)

  def day_of_the_week(year, month, day) do
    days = date_to_gregorian_days(year, month, day)
    Calendar.ISO.iso_days_to_day_of_week(days, :monday)
  end

  def iso_week_number(date) do
    # The Thursday of each ISO week determines the week year. The
    # first Thursday falls in the first seven days of that year.
    days = date_to_gregorian_days(date)
    thursday = days + 4 - Calendar.ISO.iso_days_to_day_of_week(days, :monday)
    {year, _, _} = gregorian_days_to_date(thursday)
    {year, 1 + div(thursday - date_to_gregorian_days(year, 1, 1), 7)}
  end

  def time_to_seconds({hour, minute, second}), do: hour * 3600 + minute * 60 + second

  def seconds_to_time(seconds) when is_integer(seconds) and seconds >= 0 and seconds < 86_400,
    do: {div(seconds, 3600), rem(div(seconds, 60), 60), rem(seconds, 60)}

  def seconds_to_daystime(seconds) when is_integer(seconds) do
    days = Integer.floor_div(seconds, 86_400)
    {days, seconds_to_time(seconds - days * 86_400)}
  end

  def datetime_to_gregorian_seconds({date, time}),
    do: date_to_gregorian_days(date) * 86_400 + time_to_seconds(time)

  def gregorian_seconds_to_datetime(seconds) when is_integer(seconds) and seconds >= 0 do
    {days, time} = seconds_to_daystime(seconds)
    {gregorian_days_to_date(days), time}
  end
end
