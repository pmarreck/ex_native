defmodule ExNative.Std.Time do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  @compile {:no_warn_undefined, ExNative.Native.CalendarDurationInput}
  @compile {:no_warn_undefined, ExNative.Native.CalendarUnix}
  import Kernel, except: [to_string: 1]

  def new(hour, minute, second), do: new(hour, minute, second, {0, 0}, Calendar.ISO)

  def new(hour, minute, second, fraction), do: new(hour, minute, second, fraction, Calendar.ISO)

  def new(hour, minute, second, value, calendar) when is_integer(value) do
    validate_time(hour, minute, second, {value, 6}, calendar)
  end

  def new(hour, minute, second, {_, _} = fraction, calendar) do
    validate_time(hour, minute, second, fraction, calendar)
  end

  defp validate_time(hour, minute, second, {value, precision} = fraction, calendar)
      when {is_integer(hour), is_integer(minute), is_integer(second), is_integer(value), is_integer(precision)} ==
             {true, true, true, true, true} do
    case :exnative_bif.calendar_valid_time(calendar, hour, minute, second, fraction) do
      true ->
        {:ok, %Time{calendar: calendar, hour: hour, minute: minute, second: second, microsecond: fraction}}

      false ->
        {:error, :invalid_time}
    end
  end

  def new!(hour, minute, second), do: new!(hour, minute, second, {0, 0}, Calendar.ISO)

  def new!(hour, minute, second, fraction), do: new!(hour, minute, second, fraction, Calendar.ISO)

  def new!(hour, minute, second, fraction, calendar) do
    case new(hour, minute, second, fraction, calendar) do
      {:ok, %Time{} = time} -> time
      {:error, :invalid_time} -> :erlang.error(ArgumentError.exception("cannot build time, reason: :invalid_time"))
    end
  end

  def to_string(%{calendar: calendar, hour: hour, minute: minute, second: second, microsecond: fraction}) do
    :exnative_bif.calendar_time_to_string(calendar, hour, minute, second, fraction)
  end

  def from_erl(tuple), do: from_erl(tuple, {0, 0}, Calendar.ISO)

  def from_erl(tuple, fraction), do: from_erl(tuple, fraction, Calendar.ISO)

  def from_erl({hour, minute, second}, fraction, calendar) do
    case new(hour, minute, second, fraction) do
      {:ok, %Time{} = iso} ->
        {:ok, %Time{} = converted} = convert(iso, calendar)
        {:ok, converted}

      {:error, :invalid_time} ->
        {:error, :invalid_time}
    end
  end

  def from_erl!(tuple), do: from_erl!(tuple, {0, 0}, Calendar.ISO)

  def from_erl!(tuple, fraction), do: from_erl!(tuple, fraction, Calendar.ISO)

  def from_erl!(tuple, fraction, calendar) do
    case from_erl(tuple, fraction, calendar) do
      {:ok, %Time{} = time} ->
        time

      {:error, :invalid_time} ->
        message = <<"cannot convert ", Kernel.inspect(tuple)::binary, " to time, reason: :invalid_time">>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def to_erl(time) do
    %{hour: hour, minute: minute, second: second} = convert!(time, Calendar.ISO)
    {hour, minute, second}
  end

  def utc_now, do: utc_now(:native, Calendar.ISO)

  def utc_now(unit) when unit == :native when unit == :microsecond when unit == :millisecond when unit == :second,
    do: utc_now(unit, Calendar.ISO)

  def utc_now(calendar), do: utc_now(:native, calendar)

  def utc_now(unit, calendar)
      when unit == :native when unit == :microsecond when unit == :millisecond when unit == :second do
    {_, _, _, hour, minute, second, {value, precision}} = ExNative.Native.CalendarUnix.utc_fields(unit)
    iso_time = %Time{calendar: Calendar.ISO, hour: hour, minute: minute, second: second,
      microsecond: {value, precision}}

    convert!(iso_time, calendar)
  end

  def add(time, amount), do: add(time, amount, :second)

  def add(time, amount, :hour) when is_integer(amount), do: add_in_unit(time, amount * 3_600, :second)
  def add(time, amount, :minute) when is_integer(amount), do: add_in_unit(time, amount * 60, :second)
  def add(time, amount, unit) when is_integer(amount), do: add_in_unit(time, amount, unit)

  def shift(%{calendar: calendar, hour: hour, minute: minute, second: second, microsecond: fraction}, duration) do
    {hour, minute, second, fraction} =
      :exnative_bif.calendar_shift_time(calendar, hour, minute, second, fraction, __duration__!(duration))

    %Time{calendar: calendar, hour: hour, minute: minute, second: second, microsecond: fraction}
  end

  def __duration__!(duration), do: ExNative.Native.CalendarDurationInput.normalize(duration, :time)

  defp add_in_unit(%{calendar: calendar, microsecond: {_, precision} = microsecond,
                     hour: hour, minute: minute, second: second}, amount, unit) do
    require_time_unit!(unit)
    precision = max(Calendar.ISO.time_unit_to_precision(unit), precision)
    {hour, minute, second, {microsecond, _}} =
      Calendar.ISO.shift_time_unit({hour, minute, second, microsecond}, amount, unit)

    %Time{calendar: calendar, hour: hour, minute: minute, second: second,
      microsecond: {microsecond, precision}}
  end

  defp require_time_unit!(:second), do: :ok
  defp require_time_unit!(:millisecond), do: :ok
  defp require_time_unit!(:microsecond), do: :ok
  defp require_time_unit!(:nanosecond), do: :ok
  defp require_time_unit!(unit) when {is_integer(unit), unit > 0} == {true, true}, do: :ok

  defp require_time_unit!(unit) do
    message = <<"unsupported time unit. Expected :hour, :minute, :second, :millisecond, ",
      ":microsecond, :nanosecond, or a positive integer, got ", Kernel.inspect(unit)::binary>>
    :erlang.error(ArgumentError.exception(message))
  end

  def compare(%{calendar: calendar} = left, %{calendar: calendar} = right) do
    order(clock_fields(left), clock_fields(right))
  end

  def compare(left, right) do
    {left_parts, left_width} = day_fraction(left)
    {right_parts, right_width} = day_fraction(right)
    order(left_parts * right_width, right_parts * left_width)
  end

  def before?(left, right), do: compare(left, right) == :lt
  def after?(left, right), do: compare(left, right) == :gt

  def truncate(%Time{microsecond: microsecond} = time, precision) do
    %{time | microsecond: Calendar.truncate(microsecond, precision)}
  end

  defp order(left, right) do
    case {left < right, left > right} do
      {true, false} -> :lt
      {false, true} -> :gt
      _ -> :eq
    end
  end

  def diff(left, right), do: diff(left, right, :second)
  def diff(left, right, :hour), do: div(diff_in_unit(left, right, :second), 3_600)
  def diff(left, right, :minute), do: div(diff_in_unit(left, right, :second), 60)
  def diff(left, right, unit), do: diff_in_unit(left, right, unit)

  defp diff_in_unit(%{calendar: Calendar.ISO} = left, %{calendar: Calendar.ISO} = right, unit) do
    delta = clock_microseconds(left) - clock_microseconds(right)
    System.convert_time_unit(delta, :microsecond, unit)
  end

  defp diff_in_unit(left, right, unit) do
    left_fraction = day_fraction(left)
    right_fraction = day_fraction(right)
    left_units = Calendar.ISO.iso_days_to_unit({0, left_fraction}, unit)
    right_units = Calendar.ISO.iso_days_to_unit({0, right_fraction}, unit)
    left_units - right_units
  end

  def from_seconds_after_midnight(seconds), do: from_seconds_after_midnight(seconds, {0, 0})

  def from_seconds_after_midnight(seconds, microsecond) do
    from_seconds_after_midnight(seconds, microsecond, Calendar.ISO)
  end

  def from_seconds_after_midnight(seconds, microsecond, calendar) when is_integer(seconds) do
    within_day = Integer.mod(seconds, 86_400)
    {hour, minute, second, {_, _}} =
      :exnative_bif.calendar_time_from_day_fraction(calendar, {within_day, 86_400})

    %Time{calendar: calendar, hour: hour, minute: minute, second: second, microsecond: microsecond}
  end

  def to_seconds_after_midnight(%{microsecond: {microsecond, _}} = time) do
    seconds = Calendar.ISO.iso_days_to_unit({0, day_fraction(time)}, :second)
    {seconds, microsecond}
  end

  def convert(%{calendar: calendar, hour: hour, minute: minute, second: second,
                microsecond: microsecond}, calendar) do
    {:ok, %Time{calendar: calendar, hour: hour, minute: minute, second: second, microsecond: microsecond}}
  end

  def convert(%{microsecond: {_, precision}} = time, calendar) do
    {hour, minute, second, {microsecond, _}} =
      :exnative_bif.calendar_time_from_day_fraction(calendar, day_fraction(time))

    {:ok, %Time{calendar: calendar, hour: hour, minute: minute, second: second,
      microsecond: {microsecond, precision}}}
  end

  def convert!(time, calendar) do
    {:ok, converted} = convert(time, calendar)
    converted
  end

  def from_iso8601(text), do: from_iso8601(text, Calendar.ISO)

  def from_iso8601(text, calendar) do
    case Calendar.ISO.parse_time(text) do
      {:ok, {hour, minute, second, {microsecond, precision}}} ->
        iso = %Time{calendar: Calendar.ISO, hour: hour, minute: minute, second: second,
          microsecond: {microsecond, precision}}
        {:ok, %Time{} = converted} = convert(iso, calendar)
        {:ok, converted}

      {:error, reason} ->
        {:error, reason}
    end
  end

  def from_iso8601!(text), do: from_iso8601!(text, Calendar.ISO)

  def from_iso8601!(text, calendar) do
    case from_iso8601(text, calendar) do
      {:ok, time} -> time
      {:error, reason} ->
        message = <<"cannot parse ", Kernel.inspect(text)::binary,
          " as time, reason: ", Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def to_iso8601(time), do: to_iso8601(time, :extended)

  def to_iso8601(%{calendar: Calendar.ISO} = time, format)
      when format == :extended when format == :basic do
    iso_text(time, format)
  end

  def to_iso8601(%{calendar: _} = time, format) when format == :extended when format == :basic do
    iso_text(convert!(time, Calendar.ISO), format)
  end

  defp iso_text(%{hour: hour, minute: minute, second: second, microsecond: microsecond}, format) do
    Calendar.ISO.time_to_string(hour, minute, second, microsecond, format)
  end

  defp clock_fields(%{hour: hour, minute: minute, second: second, microsecond: {microsecond, _}}) do
    {hour, minute, second, microsecond}
  end

  defp clock_microseconds(time) do
    {hour, minute, second, microsecond} = clock_fields(time)
    (hour * 3_600 + minute * 60 + second) * 1_000_000 + microsecond
  end

  defp day_fraction(%{calendar: calendar, hour: hour, minute: minute, second: second,
                      microsecond: {_, _} = microsecond}) do
    :exnative_bif.calendar_time_to_day_fraction(calendar, hour, minute, second, microsecond)
  end
end

defmodule ExNative.Std.String.Chars.Time do
  @moduledoc false

  def to_string(value), do: Time.to_string(value)
end
