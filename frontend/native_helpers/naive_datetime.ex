defmodule ExNative.Std.NaiveDateTime do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  @compile {:no_warn_undefined, ExNative.Native.CalendarConversion}
  import Kernel, except: [to_string: 1]

  def convert(%NaiveDateTime{calendar: calendar} = wall, calendar), do: {:ok, wall}

  def convert(wall, calendar) do
    case ExNative.Native.CalendarConversion.convert_fields(wall, calendar) do
      {:ok, {year, month, day, hour, minute, second, microsecond}} ->
        {:ok, %NaiveDateTime{calendar: calendar, year: year, month: month, day: day,
          hour: hour, minute: minute, second: second, microsecond: microsecond}}

      {:error, reason} ->
        {:error, reason}
    end
  end

  def convert!(wall, calendar) do
    case convert(wall, calendar) do
      {:ok, converted} -> converted
      {:error, :incompatible_calendars} ->
        message = <<"cannot convert ", inspect_calendar_input(wall)::binary,
          " to target calendar ", Kernel.inspect(calendar)::binary, ", reason: ",
          Kernel.inspect(wall.calendar)::binary, " and ", Kernel.inspect(calendar)::binary,
          " have different day rollover moments, making this conversion ambiguous">>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def compare(%{calendar: left_calendar} = left, %{calendar: right_calendar} = right) do
    case Calendar.compatible_calendars?(left_calendar, right_calendar) do
      true ->
        left_days = ExNative.Native.CalendarConversion.to_iso_days(left)
        right_days = ExNative.Native.CalendarConversion.to_iso_days(right)

        case {left_days < right_days, left_days > right_days} do
          {true, false} -> :lt
          {false, true} -> :gt
          _ -> :eq
        end

      false ->
        message = <<"cannot compare ", inspect_calendar_input(left)::binary, " with ",
          inspect_calendar_input(right)::binary, ".\n\n",
          "This comparison would be ambiguous as their calendars have incompatible day rollover moments.\n",
          "Specify an exact time of day (using `DateTime`s) to resolve this ambiguity\n">>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def before?(left, right), do: compare(left, right) == :lt
  def after?(left, right), do: compare(left, right) == :gt

  def diff(left, right), do: diff(left, right, :second)
  def diff(left, right, :day), do: div(diff_in_unit(left, right, :second), 86_400)
  def diff(left, right, :hour), do: div(diff_in_unit(left, right, :second), 3_600)
  def diff(left, right, :minute), do: div(diff_in_unit(left, right, :second), 60)
  def diff(left, right, unit), do: diff_in_unit(left, right, unit)

  defp diff_in_unit(%{calendar: left_calendar} = left, %{calendar: right_calendar} = right, unit) do
    case Calendar.compatible_calendars?(left_calendar, right_calendar) do
      true ->
        ExNative.Native.CalendarConversion.require_datetime_unit!(unit)
        left_units = Calendar.ISO.iso_days_to_unit(ExNative.Native.CalendarConversion.to_iso_days(left), unit)
        right_units = Calendar.ISO.iso_days_to_unit(ExNative.Native.CalendarConversion.to_iso_days(right), unit)
        left_units - right_units

      false ->
        message = <<"cannot calculate the difference between ", inspect_calendar_input(left)::binary,
          " and ", inspect_calendar_input(right)::binary,
          " because their calendars are not compatible and thus the result would be ambiguous">>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def to_string(%{calendar: calendar, year: year, month: month, day: day, hour: hour, minute: minute,
                  second: second, microsecond: microsecond}) do
    :exnative_bif.calendar_naive_datetime_to_string(calendar, year, month, day, hour, minute, second, microsecond)
  end

  defp inspect_calendar_input(input) do
    case input do
      %NaiveDateTime{} = datetime -> inspect_naive_datetime(datetime)
      value -> Kernel.inspect(value, custom_options: [sort_maps: true])
    end
  end

  defp inspect_naive_datetime(%{calendar: Calendar.ISO, year: year} = datetime)
      when year < -9_999 when year > 9_999 do
    %{month: month, day: day, hour: hour, minute: minute, second: second, microsecond: microsecond} = datetime
    <<"NaiveDateTime.new!(", :erlang.integer_to_binary(year)::binary, ", ",
      :erlang.integer_to_binary(month)::binary, ", ", :erlang.integer_to_binary(day)::binary, ", ",
      :erlang.integer_to_binary(hour)::binary, ", ", :erlang.integer_to_binary(minute)::binary, ", ",
      :erlang.integer_to_binary(second)::binary, ", ", Kernel.inspect(microsecond)::binary, ")">>
  end

  defp inspect_naive_datetime(%{calendar: calendar} = datetime) do
    suffix = ExNative.Native.CalendarConversion.inspect_suffix(calendar)
    <<"~N[", to_string(datetime)::binary, suffix::binary, "]">>
  end

  def beginning_of_day(%{calendar: calendar, microsecond: {_, precision}} = datetime) do
    days = ExNative.Native.CalendarConversion.to_iso_days(datetime)
    boundary = :exnative_bif.calendar_iso_days_to_beginning_of_day(calendar, days)
    from_iso_days(boundary, calendar, precision)
  end

  def end_of_day(%{calendar: calendar, microsecond: {_, precision}} = datetime) do
    days = ExNative.Native.CalendarConversion.to_iso_days(datetime)
    boundary = :exnative_bif.calendar_iso_days_to_end_of_day(calendar, days)
    ending = from_iso_days(boundary, calendar, precision)
    %{microsecond: {microsecond, _}} = ending
    quantum = Integer.pow(10, 6 - precision)
    %{ending | microsecond: {div(microsecond, quantum) * quantum, precision}}
  end

  def truncate(%NaiveDateTime{microsecond: microsecond} = datetime, precision) do
    %{datetime | microsecond: Calendar.truncate(microsecond, precision)}
  end

  def truncate(%{calendar: calendar, year: year, month: month, day: day, hour: hour,
                 minute: minute, second: second, microsecond: microsecond}, precision) do
    %NaiveDateTime{calendar: calendar, year: year, month: month, day: day,
      hour: hour, minute: minute, second: second, microsecond: Calendar.truncate(microsecond, precision)}
  end

  def add(wall, amount), do: add(wall, amount, :second)

  def add(wall, amount, :day) when is_integer(amount), do: add_in_unit(wall, amount * 86_400, :second)
  def add(wall, amount, :hour) when is_integer(amount), do: add_in_unit(wall, amount * 3_600, :second)
  def add(wall, amount, :minute) when is_integer(amount), do: add_in_unit(wall, amount * 60, :second)
  def add(wall, amount, unit) when is_integer(amount), do: add_in_unit(wall, amount, unit)

  defp add_in_unit(%{calendar: calendar, microsecond: {_, precision}} = wall, amount, unit) do
    ExNative.Native.CalendarConversion.require_datetime_unit!(unit)
    precision = max(Calendar.ISO.time_unit_to_precision(unit), precision)
    days = ExNative.Native.CalendarConversion.to_iso_days(wall)
    shifted = Calendar.ISO.shift_time_unit(days, amount, unit)
    from_iso_days(shifted, calendar, precision)
  end

  defp from_iso_days(days, calendar, precision) do
    {year, month, day, hour, minute, second, {microsecond, _}} =
      :exnative_bif.calendar_from_iso_days(calendar, days)

    %NaiveDateTime{calendar: calendar, year: year, month: month, day: day,
      hour: hour, minute: minute, second: second, microsecond: {microsecond, precision}}
  end
end
