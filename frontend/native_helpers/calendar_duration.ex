defmodule ExNative.Native.CalendarDuration do
  @moduledoc false
  @compile {:no_warn_undefined, ExNative.Native.CalendarISOText}

  def parse(<<"P", rest::binary>>) when {byte_size(rest) >= 1, byte_size(rest) <= 191} == {true, true},
    do: components(rest, 1, :date, -1, %Duration{}, 0)

  def parse(<<sign, "P", rest::binary>>)
      when {sign == ?+, byte_size(rest) >= 1, byte_size(rest) <= 190} == {true, true, true}
      when {sign == ?-, byte_size(rest) >= 1, byte_size(rest) <= 190} == {true, true, true},
      do: components(rest, sign_value(sign), :date, -1, %Duration{}, 0)

  def parse(_text), do: {:error, :invalid_duration}

  defp sign_value(?-), do: -1
  defp sign_value(?+), do: 1

  defp components("", _sign, _phase, _previous, duration, present) do
    {:ok, duration, present}
  end

  defp components(<<"T", rest::binary>>, sign, :date, _previous, duration, present)
       when byte_size(rest) > 0 do
    components(rest, sign, :time, 3, duration, present)
  end

  defp components(text, sign, phase, previous, duration, present) do
    case Integer.parse(text) do
      {integer, <<separator, _::binary>> = fraction}
          when {phase, previous < 6, separator} == {:time, true, ?.}
          when {phase, previous < 6, separator} == {:time, true, ?,} ->
        decimal_second(text, integer, fraction, sign, duration, present)

      {integer, <<unit, rest::binary>>} ->
        case unit_position(phase, unit) do
          index when {index > previous, index >= 0} == {true, true} ->
            duration = put_unit(duration, index, integer * sign)
            components(rest, sign, phase, index, duration, mark(present, index))

          _ -> invalid(phase)
        end

      _ -> invalid(phase)
    end
  end

  defp decimal_second(text, seconds, fraction, sign, duration, present) do
    case ExNative.Native.CalendarISOText.read_fraction(fraction) do
      {{value, precision}, "S"} ->
        value = case text do
          <<?-, _::binary>> -> -value
          _ -> value
        end

        duration = %{duration | second: seconds * sign, microsecond: {value * sign, precision}}
        {:ok, duration, mark(mark(present, 6), 7)}

      _ -> {:error, :invalid_time_component}
    end
  end

  defp invalid(:date), do: {:error, :invalid_date_component}
  defp invalid(:time), do: {:error, :invalid_time_component}

  defp mark(present, index), do: :erlang.bor(present, :erlang.bsl(1, index))

  defp unit_position(:date, ?Y), do: 0
  defp unit_position(:date, ?M), do: 1
  defp unit_position(:date, ?W), do: 2
  defp unit_position(:date, ?D), do: 3
  defp unit_position(:time, ?H), do: 4
  defp unit_position(:time, ?M), do: 5
  defp unit_position(:time, ?S), do: 6
  defp unit_position(_phase, _unit), do: -1

  defp put_unit(duration, 0, value), do: %{duration | year: value}
  defp put_unit(duration, 1, value), do: %{duration | month: value}
  defp put_unit(duration, 2, value), do: %{duration | week: value}
  defp put_unit(duration, 3, value), do: %{duration | day: value}
  defp put_unit(duration, 4, value), do: %{duration | hour: value}
  defp put_unit(duration, 5, value), do: %{duration | minute: value}
  defp put_unit(duration, 6, value), do: %{duration | second: value}

  def unit_pairs(%Duration{} = duration, present) do
    tail = add_pair([], present, 0, :year, duration.year)
    tail = add_pair(tail, present, 1, :month, duration.month)
    tail = add_pair(tail, present, 2, :week, duration.week)
    tail = add_pair(tail, present, 3, :day, duration.day)
    tail = add_pair(tail, present, 4, :hour, duration.hour)
    tail = add_pair(tail, present, 5, :minute, duration.minute)

    case :erlang.band(present, :erlang.bsl(1, 7)) do
      0 -> add_pair(tail, present, 6, :second, duration.second)
      _ -> [{:second, duration.second}, {:microsecond, duration.microsecond} | tail]
    end
  end

  defp add_pair(tail, present, position, unit, value) do
    case :erlang.band(present, :erlang.bsl(1, position)) do
      0 -> tail
      _ -> [{unit, value} | tail]
    end
  end
end

defmodule ExNative.Native.CalendarDurationInput do
  @moduledoc false

  def normalize(%Duration{} = duration, _scale), do: duration

  def normalize(pairs, scale) do
    Enumerable.reduce(pairs, {:cont, :ok}, fn {unit, _} = pair, :ok ->
      validate_scale!(unit, scale)
      validate_component!(pair)
      {:cont, :ok}
    end)
    Kernel.struct!(Duration, pairs)
  end

  def inspect_argument(%Duration{} = duration) do
    parts = explicit_component([], "microsecond", duration.microsecond)
    parts = explicit_component(parts, "second", duration.second)
    parts = explicit_component(parts, "minute", duration.minute)
    parts = explicit_component(parts, "hour", duration.hour)
    parts = explicit_component(parts, "day", duration.day)
    parts = explicit_component(parts, "week", duration.week)
    parts = explicit_component(parts, "month", duration.month)
    parts = explicit_component(parts, "year", duration.year)
    <<"%Duration{", Enum.join(parts, ", ")::binary, "}">>
  end

  def inspect_argument(duration), do: Kernel.inspect(duration)

  defp explicit_component(parts, _name, 0), do: parts
  defp explicit_component(parts, _name, {0, 0}), do: parts

  defp explicit_component(parts, name, value),
    do: [<<name::binary, ": ", Kernel.inspect(value)::binary>> | parts]

  defp validate_scale!(_unit, :all), do: :ok

  defp validate_scale!(unit, scale) do
    actual = unit_scale(unit)

    case actual do
      ^scale -> :ok
      :unknown -> invalid_unit!(unit, "unknown", units_for(scale))
      _ -> invalid_unit!(unit, "unsupported", units_for(scale))
    end
  end

  defp unit_scale(unit) when :erlang.is_map_key(unit, %{year: true, month: true, week: true, day: true}), do: :date
  defp unit_scale(unit) when :erlang.is_map_key(unit, %{hour: true, minute: true, second: true, microsecond: true}), do: :time
  defp unit_scale(_), do: :unknown

  defp units_for(:date), do: ":year, :month, :week, :day"
  defp units_for(:time), do: ":hour, :minute, :second, :microsecond"

  defp validate_component!({:microsecond, {ticks, precision}})
       when {is_integer(ticks), is_integer(precision), precision >= 0, precision <= 6} ==
              {true, true, true, true},
       do: :ok

  defp validate_component!({:microsecond, value}) do
    message = <<"unsupported value ", Kernel.inspect(value)::binary,
      " for :microsecond. Expected a tuple {ms, precision} where precision is an integer from 0 to 6">>
    :erlang.error(ArgumentError.exception(message))
  end

  defp validate_component!({unit, value}) do
    case {unit_scale(unit), is_integer(value)} do
      {:unknown, _} ->
        invalid_unit!(unit, "unknown", ":year, :month, :week, :day, :hour, :minute, :second, :microsecond")

      {_, true} -> :ok

      {_, false} ->
        message = <<"unsupported value ", Kernel.inspect(value)::binary, " for ",
          Kernel.inspect(unit)::binary, ". Expected an integer">>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  defp invalid_unit!(unit, adjective, expected) do
    message = <<adjective::binary, " unit ", Kernel.inspect(unit)::binary, ". Expected ", expected::binary>>
    :erlang.error(ArgumentError.exception(message))
  end
end

defmodule ExNative.Std.Duration do
  @moduledoc false
  alias ExNative.Native.CalendarDuration
  alias ExNative.Native.CalendarDurationInput

  def new!(pairs), do: CalendarDurationInput.normalize(pairs, :all)

  def __struct__(pairs) do
    result = Enumerable.reduce(pairs, {:cont, %Duration{}}, &assign_component/2)
    elem(result, 1)
  end

  defp assign_component({key, value}, duration), do: {:cont, %{duration | key => value}}

  def from_iso8601(text) when is_binary(text) do
    case CalendarDuration.parse(text) do
      {:ok, %Duration{} = duration, _present} -> {:ok, duration}
      {:error, reason} -> {:error, reason}
    end
  end

  def from_iso8601!(text) when is_binary(text) do
    case from_iso8601(text) do
      {:ok, %Duration{} = duration} -> duration
      {:error, reason} when is_atom(reason) ->
        message = <<"failed to parse duration \"", text::binary, "\". reason: ", Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end
end
