defmodule ExNative.Native.CalendarISOShift do
  @moduledoc false

  def date(year, month, day, %Duration{hour: 0, minute: 0, second: 0, microsecond: {0, _}} = span) do
    case {months(span), days(span)} do
      {{:ok, months}, {:ok, 0}} -> by_months({year, month, day}, months)
      {{:ok, months}, {:ok, days}} -> Calendar.ISO.shift_days(by_months({year, month, day}, months), days)
      _ -> :erlang.error(:badarith)
    end
  end

  def date(_year, _month, _day, _span) do
    :erlang.error(ArgumentError.exception("cannot shift date by time scale unit. Expected :year, :month, :week, :day"))
  end

  def naive_datetime(year, month, day, hour, minute, second, fraction, %Duration{} = span) do
    case {months(span), days(span), clock_seconds(span)} do
      {{:ok, months}, {:ok, days}, {:ok, clock_seconds}} ->
        {year, month, day} = by_months({year, month, day}, months)
        fields = {year, month, day, hour, minute, second, fraction}
        by_microseconds(by_seconds(fields, days * 86_400 + clock_seconds), span.microsecond)

      _ -> :erlang.error(:badarith)
    end
  end

  def time(hour, minute, second, fraction, %Duration{year: 0, month: 0, week: 0, day: 0} = span) do
    case clock_seconds(span) do
      {:ok, seconds} -> by_microseconds(by_seconds({hour, minute, second, fraction}, seconds), span.microsecond)
      :invalid -> :erlang.error(:badarith)
    end
  end

  def time(_hour, _minute, _second, _fraction, _span) do
    :erlang.error(ArgumentError.exception("cannot shift time by date scale unit. Expected :hour, :minute, :second, :microsecond"))
  end

  defp months(%Duration{year: year, month: month})
       when :erlang.andalso(is_integer(year), is_integer(month)),
       do: {:ok, year * 12 + month}

  defp months(_span), do: :invalid

  defp days(%Duration{week: week, day: day})
       when :erlang.andalso(is_integer(week), is_integer(day)),
       do: {:ok, week * 7 + day}

  defp days(_span), do: :invalid

  defp clock_seconds(%Duration{hour: hour, minute: minute, second: second})
       when :erlang.andalso(is_integer(hour), :erlang.andalso(is_integer(minute), is_integer(second))),
       do: {:ok, (hour * 60 + minute) * 60 + second}

  defp clock_seconds(_span), do: :invalid

  defp by_months(date, 0), do: date

  defp by_months({year, month, day}, offset) do
    position = month - 1 + offset
    new_year = year + Integer.floor_div(position, 12)
    new_month = Integer.mod(position, 12) + 1
    last_day = Calendar.ISO.days_in_month(new_year, new_month)
    {new_year, new_month, min(day, last_day)}
  end

  defp by_seconds(fields, 0), do: fields
  defp by_seconds(fields, offset), do: Calendar.ISO.shift_time_unit(fields, offset, :second)

  defp by_microseconds(fields, 0), do: fields

  defp by_microseconds(fields, {ticks, _} = offset) when is_integer(ticks),
    do: Calendar.ISO.shift_time_unit(fields, offset, :microsecond)

  defp by_microseconds(fields, offset) when is_integer(offset),
    do: Calendar.ISO.shift_time_unit(fields, offset, :microsecond)

  defp by_microseconds(_fields, _offset), do: :erlang.error(:badarith)
end
