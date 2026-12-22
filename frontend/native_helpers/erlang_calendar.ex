defmodule ExNative.Std.Erlang.Calendar do
  @moduledoc false

  # The one-argument form returns whole seconds. Discard the fractional
  # digits before applying the zone, even for times before the Unix epoch.
  def rfc3339_to_system_time(text) when is_binary(text) do
    timestamp(:erlang.binary_to_list(text), text)
  end
  def rfc3339_to_system_time(text) when is_list(text), do: timestamp(text, text)

  defp timestamp([y1, y2, y3, y4, ?-, m1, m2, ?-, d1, d2, _, h1, h2, ?:, i1, i2, ?:, s1, s2 | zone], original) do
    date = {:erlang.list_to_integer([y1, y2, y3, y4]), pair(m1, m2), pair(d1, d2)}
    time = {pair(h1, h2), pair(i1, i2), pair(s1, s2)}
    seconds = datetime_to_gregorian_seconds({date, time}) - offset(zone)
    # OTP enforces the year range after converting to UTC.
    if seconds >= 0 and seconds < 315_569_520_000 do
      seconds - 62_167_219_200
    else
      :erlang.error({:badarg, [original, []]})
    end
  end

  defp pair(a, b), do: :erlang.list_to_integer([a, b])
  # OTP skips dots as well as digits in the seconds precision form.
  defp offset([?. | rest]), do: offset(rest)
  defp offset([digit | rest]) when digit >= ?0 and digit <= ?9, do: offset(rest)
  defp offset([z]) when z == ?Z or z == ?z, do: 0
  defp offset(zone) do
    [sign, a, b | tail] = zone
    hours = pair(a, b)
    minutes =
      case tail do
        [] -> 0
        [?:, c, d] -> pair(c, d)
        _ -> :erlang.error({:case_clause, tail})
      end
    delta = (hours * 60 + minutes) * 60
    case sign do
      ?+ -> delta
      ?- -> -delta
      _ -> :erlang.error({:case_clause, sign})
    end
  end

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
