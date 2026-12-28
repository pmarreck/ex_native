defmodule ExNative.Std.NaiveDateTime do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  @compile {:no_warn_undefined, ExNative.Native.CalendarConversion}
  @compile {:no_warn_undefined, ExNative.Native.CalendarISOFormat}
  @compile {:no_warn_undefined, ExNative.Native.CalendarUnix}
  alias ExNative.Native.CalendarISOFormat
  import Kernel, except: [to_string: 1]

  def new(%Date{calendar: calendar} = date, %Time{calendar: calendar} = time) do
    %{year: year, month: month, day: day} = date
    %{hour: hour, minute: minute, second: second, microsecond: microsecond} = time
    {:ok, wall({year, month, day, hour, minute, second, microsecond}, calendar)}
  end

  def new(year, month, day, hour, minute, second),
    do: new(year, month, day, hour, minute, second, {0, 0}, Calendar.ISO)

  def new(year, month, day, hour, minute, second, microsecond),
    do: new(year, month, day, hour, minute, second, microsecond, Calendar.ISO)

  def new(year, month, day, hour, minute, second, microsecond, calendar) when is_integer(microsecond) do
    validate_wall({year, month, day, hour, minute, second, {microsecond, 6}}, calendar)
  end

  def new(year, month, day, hour, minute, second, microsecond, calendar) do
    validate_wall({year, month, day, hour, minute, second, microsecond}, calendar)
  end

  def new!(%Date{calendar: calendar} = date, %Time{calendar: calendar} = time) do
    {:ok, %NaiveDateTime{} = result} = new(date, time)
    result
  end

  def new!(year, month, day, hour, minute, second),
    do: new!(year, month, day, hour, minute, second, {0, 0}, Calendar.ISO)

  def new!(year, month, day, hour, minute, second, microsecond),
    do: new!(year, month, day, hour, minute, second, microsecond, Calendar.ISO)

  def new!(year, month, day, hour, minute, second, microsecond, calendar) do
    case new(year, month, day, hour, minute, second, microsecond, calendar) do
      {:ok, %NaiveDateTime{} = result} ->
        result

      {:error, reason} ->
        message = <<"cannot build naive datetime, reason: ", Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  defp validate_wall({year, month, day, hour, minute, second, microsecond} = fields, calendar) do
    case :exnative_bif.calendar_valid_date(calendar, year, month, day) do
      true ->
        case :exnative_bif.calendar_valid_time(calendar, hour, minute, second, microsecond) do
          true -> {:ok, wall(fields, calendar)}
          false -> {:error, :invalid_time}
          _ -> :erlang.error(:badarg)
        end

      false ->
        {:error, :invalid_date}

      _ ->
        :erlang.error(:badarg)
    end
  end

  defp wall({year, month, day, hour, minute, second, microsecond}, calendar) do
    %NaiveDateTime{calendar: calendar, year: year, month: month, day: day,
      hour: hour, minute: minute, second: second, microsecond: microsecond}
  end

  def from_erl(tuple), do: from_erl(tuple, {0, 0}, Calendar.ISO)

  def from_erl(tuple, microsecond), do: from_erl(tuple, microsecond, Calendar.ISO)

  def from_erl({{year, month, day}, {hour, minute, second}}, microsecond, calendar) do
    case new(year, month, day, hour, minute, second, microsecond) do
      {:ok, %NaiveDateTime{} = iso} ->
        case convert(iso, calendar) do
          {:ok, %NaiveDateTime{} = converted} -> {:ok, converted}
          {:error, :incompatible_calendars} -> {:error, :incompatible_calendars}
        end

      {:error, reason} ->
        {:error, reason}
    end
  end

  def from_erl!(tuple), do: from_erl!(tuple, {0, 0}, Calendar.ISO)

  def from_erl!(tuple, microsecond), do: from_erl!(tuple, microsecond, Calendar.ISO)

  def from_erl!(tuple, microsecond, calendar) do
    case from_erl(tuple, microsecond, calendar) do
      {:ok, %NaiveDateTime{} = converted} ->
        converted

      {:error, reason} ->
        message = <<"cannot convert ", Kernel.inspect(tuple)::binary,
          " to naive datetime, reason: ", Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def to_erl(%{calendar: _} = input) do
    %{year: year, month: month, day: day, hour: hour, minute: minute, second: second} =
      convert!(input, Calendar.ISO)

    {{year, month, day}, {hour, minute, second}}
  end

  def utc_now, do: utc_now(:native, Calendar.ISO)

  def utc_now(unit) when unit == :native when unit == :microsecond when unit == :millisecond when unit == :second,
    do: utc_now(unit, Calendar.ISO)

  def utc_now(calendar), do: utc_now(:native, calendar)

  def utc_now(unit, calendar)
      when unit == :native when unit == :microsecond when unit == :millisecond when unit == :second do
    fields = ExNative.Native.CalendarUnix.utc_fields(unit)
    convert!(wall(fields, Calendar.ISO), calendar)
  end

  def to_date(%{calendar: calendar, year: year, month: month, day: day, hour: _, minute: _, second: _, microsecond: _}) do
    %Date{calendar: calendar, year: year, month: month, day: day}
  end

  def to_time(%{calendar: calendar, year: _, month: _, day: _,
        hour: hour, minute: minute, second: second, microsecond: microsecond}) do
    %Time{calendar: calendar, hour: hour, minute: minute, second: second, microsecond: microsecond}
  end

  def convert(%NaiveDateTime{calendar: calendar} = wall, calendar), do: {:ok, wall}

  def convert(wall, calendar) do
    case ExNative.Native.CalendarConversion.convert_fields(wall, calendar) do
      {:ok, {year, month, day, hour, minute, second, microsecond}} ->
        {:ok, wall({year, month, day, hour, minute, second, microsecond}, calendar)}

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

  def from_iso8601(text), do: from_iso8601(text, Calendar.ISO)

  def from_iso8601(text, calendar) do
    case Calendar.ISO.parse_naive_datetime(text) do
      {:ok, {year, month, day, hour, minute, second, {value, precision}}} ->
        wall = %NaiveDateTime{calendar: Calendar.ISO, year: year, month: month, day: day,
          hour: hour, minute: minute, second: second, microsecond: {value, precision}}

        case convert(wall, calendar) do
          {:ok, %NaiveDateTime{} = converted} -> {:ok, converted}
          {:error, :incompatible_calendars} -> {:error, :incompatible_calendars}
        end

      {:error, reason} ->
        {:error, reason}
    end
  end

  def from_iso8601!(text), do: from_iso8601!(text, Calendar.ISO)

  def from_iso8601!(text, calendar) do
    case from_iso8601(text, calendar) do
      {:ok, %NaiveDateTime{} = wall} ->
        wall

      {:error, reason} ->
        message = <<"cannot parse ", Kernel.inspect(text)::binary,
          " as naive datetime, reason: ", Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def from_gregorian_seconds(seconds), do: from_gregorian_seconds(seconds, {0, 0}, Calendar.ISO)

  def from_gregorian_seconds(seconds, microsecond), do: from_gregorian_seconds(seconds, microsecond, Calendar.ISO)

  def from_gregorian_seconds(seconds, {_, _} = microsecond, Calendar.ISO) when is_integer(seconds) do
    {days, seconds_in_day} = ExNative.Native.CalendarConversion.gregorian_day_and_seconds(seconds)
    {year, month, day} = Calendar.ISO.date_from_iso_days(days)
    hour = div(seconds_in_day, 3_600)
    minute = rem(div(seconds_in_day, 60), 60)
    second = rem(seconds_in_day, 60)

    %NaiveDateTime{calendar: Calendar.ISO, year: year, month: month, day: day,
      hour: hour, minute: minute, second: second, microsecond: microsecond}
  end

  def from_gregorian_seconds(seconds, {_, _} = fraction, calendar) when is_integer(seconds) do
    {year, month, day, hour, minute, second, {value, precision}} =
      ExNative.Native.CalendarConversion.gregorian_datetime_fields(seconds, fraction, calendar)

    %NaiveDateTime{calendar: calendar, year: year, month: month, day: day,
      hour: hour, minute: minute, second: second, microsecond: {value, precision}}
  end

  def to_gregorian_seconds(%{microsecond: {microsecond, _}} = datetime) do
    days = ExNative.Native.CalendarConversion.to_iso_days(datetime)
    {ExNative.Native.CalendarConversion.gregorian_seconds(days), microsecond}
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

  def diff(left, right), do: diff_in_unit(left, right, :second)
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

  def to_iso8601(datetime), do: to_iso8601(datetime, :extended)

  def to_iso8601(%{calendar: Calendar.ISO} = datetime, format)
      when format == :extended when format == :basic do
    CalendarISOFormat.iso8601(CalendarISOFormat.fields(datetime), format)
  end

  def to_iso8601(%{calendar: _} = datetime, format) when format == :extended when format == :basic do
    converted = convert!(datetime, Calendar.ISO)
    CalendarISOFormat.iso8601(CalendarISOFormat.fields(converted), format)
  end

  defp inspect_calendar_input(input) do
    case input do
      %NaiveDateTime{} = datetime -> ExNative.Native.CalendarNaiveInspect.render(datetime)
      %DateTime{} = datetime -> ExNative.Native.CalendarConversion.inspect_datetime(datetime)
      value -> Kernel.inspect(value, custom_options: [sort_maps: true])
    end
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

  def shift(%{calendar: calendar} = datetime, duration) do
    %{year: year, month: month, day: day, hour: hour, minute: minute, second: second,
      microsecond: fraction} = datetime

    shifted = :exnative_bif.calendar_shift_naive_datetime(calendar, year, month, day,
      hour, minute, second, fraction, Duration.new!(duration))

    wall(shifted, calendar)
  end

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

defmodule ExNative.Std.String.Chars.NaiveDateTime do
  @moduledoc false

  def to_string(value), do: NaiveDateTime.to_string(value)
end

defmodule ExNative.Native.CalendarNaiveInspect do
  @moduledoc false
  @compile {:no_warn_undefined, ExNative.Native.CalendarConversion}

  def render(%{calendar: Calendar.ISO, year: year} = datetime)
      when year < -9_999 when year > 9_999 do
    %{month: month, day: day, hour: hour, minute: minute, second: second, microsecond: microsecond} = datetime
    <<"NaiveDateTime.new!(", :erlang.integer_to_binary(year)::binary, ", ",
      :erlang.integer_to_binary(month)::binary, ", ", :erlang.integer_to_binary(day)::binary, ", ",
      :erlang.integer_to_binary(hour)::binary, ", ", :erlang.integer_to_binary(minute)::binary, ", ",
      :erlang.integer_to_binary(second)::binary, ", ", Kernel.inspect(microsecond)::binary, ")">>
  end

  def render(%{calendar: calendar} = datetime) do
    suffix = ExNative.Native.CalendarConversion.inspect_suffix(calendar)
    <<"~N[", NaiveDateTime.to_string(datetime)::binary, suffix::binary, "]">>
  end
end
