defmodule ExNative.Std.Time do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def add(time, amount), do: add(time, amount, :second)

  def add(time, amount, :hour) when is_integer(amount), do: add_in_unit(time, amount * 3_600, :second)
  def add(time, amount, :minute) when is_integer(amount), do: add_in_unit(time, amount * 60, :second)
  def add(time, amount, unit) when is_integer(amount), do: add_in_unit(time, amount, unit)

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
