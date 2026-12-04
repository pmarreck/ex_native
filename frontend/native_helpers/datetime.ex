defmodule ExNative.Std.DateTime do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  import Kernel, except: [to_string: 1]

  def utc_now, do: utc_now(Calendar.ISO)
  def utc_now(:native), do: utc_now(:native, Calendar.ISO)
  def utc_now(:microsecond), do: utc_now(:microsecond, Calendar.ISO)
  def utc_now(:millisecond), do: utc_now(:millisecond, Calendar.ISO)
  def utc_now(:second), do: utc_now(:second, Calendar.ISO)
  def utc_now(calendar), do: from_unix!(System.os_time(), :native, calendar)

  def utc_now(:native, calendar), do: read_utc(:native, calendar)
  def utc_now(:microsecond, calendar), do: read_utc(:microsecond, calendar)
  def utc_now(:millisecond, calendar), do: read_utc(:millisecond, calendar)
  def utc_now(:second, calendar), do: read_utc(:second, calendar)

  defp read_utc(unit, calendar), do: from_unix!(System.os_time(unit), unit, calendar)

  def now(zone), do: now(zone, Calendar.get_time_zone_database())

  def now("Etc/UTC", _database), do: {:ok, utc_now()}
  def now(zone, database), do: shift_zone(utc_now(), zone, database)

  def now!(zone), do: now!(zone, Calendar.get_time_zone_database())

  def now!(zone, database) do
    case now(zone, database) do
      {:ok, datetime} ->
        datetime

      {:error, reason} ->
        message = <<"cannot get current datetime in ", Kernel.inspect(zone)::binary, " time zone, reason: ",
          Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def from_unix(value), do: from_unix(value, :second, Calendar.ISO)
  def from_unix(value, unit), do: from_unix(value, unit, Calendar.ISO)

  def from_unix(value, unit, calendar) when is_integer(value) do
    case Calendar.ISO.from_unix(value, unit) do
      {:ok, {year, month, day}, {hour, minute, second}, microsecond} ->
        datetime = %DateTime{
          calendar: Calendar.ISO,
          year: year,
          month: month,
          day: day,
          hour: hour,
          minute: minute,
          second: second,
          microsecond: microsecond,
          time_zone: "Etc/UTC",
          zone_abbr: "UTC",
          utc_offset: 0,
          std_offset: 0
        }

        convert(datetime, calendar)

      {:error, reason} ->
        {:error, reason}
    end
  end

  def from_unix!(value), do: from_unix!(value, :second, Calendar.ISO)
  def from_unix!(value, unit), do: from_unix!(value, unit, Calendar.ISO)

  def from_unix!(value, unit, calendar) do
    case from_unix(value, unit, calendar) do
      {:ok, datetime} ->
        datetime

      {:error, :invalid_unix_time} ->
        message = <<"invalid Unix time ", :erlang.integer_to_binary(value)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def to_unix(datetime), do: to_unix(datetime, :second)

  def to_unix(%{utc_offset: utc_offset, std_offset: std_offset} = datetime, unit) do
    {days, fraction} = ExNative.Native.CalendarConversion.to_iso_days(datetime)
    unix_units = Calendar.ISO.iso_days_to_unit({days - 719_528, fraction}, unit)
    unix_units - System.convert_time_unit(utc_offset + std_offset, :second, unit)
  end

  def shift_zone(datetime, zone), do: shift_zone(datetime, zone, Calendar.get_time_zone_database())

  def truncate(%DateTime{microsecond: microsecond} = datetime, precision) do
    %{datetime | microsecond: Calendar.truncate(microsecond, precision)}
  end

  def truncate(%{} = fields, precision) do
    datetime = %DateTime{
      year: fields.year, month: fields.month, day: fields.day,
      hour: fields.hour, minute: fields.minute, second: fields.second, microsecond: fields.microsecond,
      time_zone: fields.time_zone, zone_abbr: fields.zone_abbr, utc_offset: fields.utc_offset,
      std_offset: fields.std_offset
    }

    %{datetime | microsecond: Calendar.truncate(datetime.microsecond, precision)}
  end

  def shift_zone(%{time_zone: zone} = datetime, zone, _database), do: {:ok, datetime}

  def shift_zone(datetime, zone, database) do
    %{calendar: calendar, microsecond: {_, precision}, utc_offset: utc, std_offset: std} = datetime
    shift_zone_for_utc_days(utc_iso_days(datetime, utc + std), calendar, precision, zone, database)
  end

  def shift_zone!(datetime, zone), do: shift_zone!(datetime, zone, Calendar.get_time_zone_database())

  def shift_zone!(datetime, zone, database) do
    case shift_zone(datetime, zone, database) do
      {:ok, shifted} -> shifted
      {:error, reason} ->
        message = <<"cannot shift ", inspect_calendar_input(datetime)::binary,
          " to ", Kernel.inspect(zone)::binary, " time zone, reason: ", Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def add(datetime, amount), do: add(datetime, amount, :second)
  def add(datetime, amount, unit), do: add(datetime, amount, unit, Calendar.get_time_zone_database())

  def add(datetime, amount, :day, database) when is_integer(amount),
    do: add_in_unit(datetime, amount * 86_400, :second, database)

  def add(datetime, amount, :hour, database) when is_integer(amount),
    do: add_in_unit(datetime, amount * 3_600, :second, database)

  def add(datetime, amount, :minute, database) when is_integer(amount),
    do: add_in_unit(datetime, amount * 60, :second, database)

  def add(datetime, amount, unit, database) when is_integer(amount),
    do: add_in_unit(datetime, amount, unit, database)

  defp add_in_unit(%{calendar: calendar} = datetime, amount, unit, database) do
    %{microsecond: {_, precision}, time_zone: zone, utc_offset: utc, std_offset: std} = datetime
    ExNative.Native.CalendarConversion.require_datetime_unit!(unit)
    precision = max(Calendar.ISO.time_unit_to_precision(unit), precision)
    wall = ExNative.Native.CalendarConversion.to_iso_days(datetime)
    shifted_wall = Calendar.ISO.shift_time_unit(wall, amount, unit)
    utc_days = apply_offset(shifted_wall, -(utc + std))

    case shift_zone_for_utc_days(utc_days, calendar, precision, zone, database) do
      {:ok, shifted} ->
        shifted

      {:error, reason} ->
        message = <<"cannot add ", :erlang.integer_to_binary(amount)::binary, " ", time_unit_text(unit)::binary,
          " to ", inspect_calendar_input(datetime)::binary, " (with time zone database ",
          Kernel.inspect(database)::binary, "), reason: ", Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  defp time_unit_text(unit) when is_integer(unit), do: :erlang.integer_to_binary(unit)
  defp time_unit_text(unit), do: :erlang.atom_to_binary(unit)

  def to_string(%{calendar: calendar} = datetime) do
    %{year: year, month: month, day: day, hour: hour, minute: minute, second: second,
      microsecond: microsecond, time_zone: zone, zone_abbr: abbreviation, utc_offset: utc, std_offset: std} = datetime

    :exnative_bif.calendar_datetime_to_string(calendar, year, month, day, hour, minute, second,
      microsecond, zone, abbreviation, utc, std)
  end

  defp inspect_calendar_input(input) do
    case input do
      %DateTime{} = datetime -> inspect_datetime(datetime)
      value -> Kernel.inspect(value, custom_options: [sort_maps: true])
    end
  end

  defp inspect_datetime(%{calendar: calendar} = datetime) do
    formatted = to_string(datetime)
    suffix = ExNative.Native.CalendarConversion.inspect_suffix(calendar)

    case utc_sigil?(datetime) do
      true -> <<"~U[", formatted::binary, suffix::binary, "]">>
      false -> <<"#DateTime<", formatted::binary, suffix::binary, ">">>
    end
  end

  defp utc_sigil?(%{time_zone: "Etc/UTC", utc_offset: 0, std_offset: 0, calendar: Calendar.ISO, year: year}),
    do: {year >= -9_999, year <= 9_999} == {true, true}

  defp utc_sigil?(%{time_zone: "Etc/UTC", utc_offset: 0, std_offset: 0}), do: true
  defp utc_sigil?(_datetime), do: false

  def compare(%{utc_offset: left_utc, std_offset: left_std} = left,
              %{utc_offset: right_utc, std_offset: right_std} = right) do
    {left_day, {left_parts, left_width}} = utc_iso_days(left, left_utc + left_std)
    {right_day, {right_parts, right_width}} = utc_iso_days(right, right_utc + right_std)
    lhs = {left_day, left_parts * right_width}
    rhs = {right_day, right_parts * left_width}

    case lhs > rhs do
      true -> :gt
      false ->
        case lhs < rhs do
          true -> :lt
          false -> :eq
        end
    end
  end

  def before?(left, right), do: compare(left, right) == :lt
  def after?(left, right), do: compare(left, right) == :gt

  def diff(left, right), do: diff(left, right, :second)
  def diff(left, right, :day), do: div(diff_in_unit(left, right, :second), 86_400)
  def diff(left, right, :hour), do: div(diff_in_unit(left, right, :second), 3_600)
  def diff(left, right, :minute), do: div(diff_in_unit(left, right, :second), 60)
  def diff(left, right, unit), do: diff_in_unit(left, right, unit)

  defp diff_in_unit(%{utc_offset: left_utc, std_offset: left_std} = left,
                   %{utc_offset: right_utc, std_offset: right_std} = right, unit) do
    ExNative.Native.CalendarConversion.require_datetime_unit!(unit)
    left_days = ExNative.Native.CalendarConversion.to_iso_days(left)
    right_days = ExNative.Native.CalendarConversion.to_iso_days(right)
    wall_delta = Calendar.ISO.iso_days_to_unit(left_days, :microsecond) -
      Calendar.ISO.iso_days_to_unit(right_days, :microsecond)
    offset_delta = right_utc + right_std - left_utc - left_std
    System.convert_time_unit(wall_delta, :microsecond, unit) +
      System.convert_time_unit(offset_delta, :second, unit)
  end

  defp utc_iso_days(datetime, offset) do
    wall_days = ExNative.Native.CalendarConversion.to_iso_days(datetime)
    apply_offset(wall_days, -offset)
  end

  defp apply_offset(days, 0), do: days

  defp apply_offset(days, seconds) do
    Calendar.ISO.add_day_fraction_to_iso_days(days, seconds, 86_400)
  end

  defp shift_zone_for_utc_days(days, calendar, precision, zone, database) do
    case :exnative_bif.calendar_utc_period(database, days, zone) do
      {:ok, %{utc_offset: utc, std_offset: std, zone_abbr: abbreviation}} ->
        wall_days = apply_offset(days, utc + std)
        {year, month, day, hour, minute, second, {microsecond, _}} =
          :exnative_bif.calendar_from_iso_days(calendar, wall_days)

        {:ok, %DateTime{
          calendar: calendar, year: year, month: month, day: day,
          hour: hour, minute: minute, second: second, microsecond: {microsecond, precision},
          time_zone: zone, zone_abbr: abbreviation, utc_offset: utc, std_offset: std
        }}

      {:error, _} = error ->
        error
    end
  end

  def from_naive(wall, time_zone) do
    from_naive(wall, time_zone, Calendar.get_time_zone_database())
  end

  def from_naive(wall, "Etc/UTC", _database) do
    {:ok, in_period(wall, "Etc/UTC", %{std_offset: 0, utc_offset: 0, zone_abbr: "UTC"})}
  end

  def from_naive(%{calendar: Calendar.ISO} = wall, time_zone, database) do
    iso_from_naive(wall, time_zone, database)
  end

  def from_naive(%{calendar: calendar} = wall, time_zone, database) do
    case NaiveDateTime.convert(wall, Calendar.ISO) do
      {:ok, iso} -> convert_result(iso_from_naive(iso, time_zone, database), calendar)
      {:error, reason} -> {:error, reason}
    end
  end

  def convert(%DateTime{calendar: calendar} = datetime, calendar), do: {:ok, datetime}

  def convert(datetime, calendar) do
    case ExNative.Native.CalendarConversion.convert_fields(datetime, calendar) do
      {:ok, {year, month, day, hour, minute, second, microsecond}} ->
        %{time_zone: time_zone, zone_abbr: zone_abbr, utc_offset: utc_offset, std_offset: std_offset} = datetime
        {:ok, %DateTime{calendar: calendar, year: year, month: month, day: day,
          hour: hour, minute: minute, second: second, microsecond: microsecond,
          time_zone: time_zone, zone_abbr: zone_abbr, utc_offset: utc_offset, std_offset: std_offset}}

      {:error, reason} ->
        {:error, reason}
    end
  end

  defp convert_result({:ok, datetime}, calendar), do: convert(datetime, calendar)
  defp convert_result({:error, reason}, _calendar), do: {:error, reason}

  defp convert_result({kind, first, second}, calendar) do
    case convert(first, calendar) do
      {:ok, first_converted} ->
        case convert(second, calendar) do
          {:ok, second_converted} -> {kind, first_converted, second_converted}
          {:error, reason} -> {:error, reason}
        end

      {:error, reason} ->
        {:error, reason}
    end
  end

  defp iso_from_naive(wall, time_zone, database) do
    case :exnative_bif.calendar_wall_period(database, wall, time_zone) do
      {:ok, period} ->
        {:ok, in_period(wall, time_zone, period)}

      {:ambiguous, early, late} ->
        {:ambiguous, in_period(wall, time_zone, early), in_period(wall, time_zone, late)}

      {:gap, {before_period, starts}, {after_period, ends}} ->
        latest_valid = NaiveDateTime.add(Map.replace!(starts, :microsecond, {999_999, 6}), -1)
        {:gap, in_period(latest_valid, time_zone, before_period), in_period(ends, time_zone, after_period)}

      {:error, reason} ->
        {:error, reason}
    end
  end

  defp in_period(wall, time_zone, period) do
    %{std_offset: std_offset, utc_offset: utc_offset, zone_abbr: zone_abbr} = period
    %{calendar: calendar, year: year, month: month, day: day, hour: hour,
      minute: minute, second: second, microsecond: microsecond} = wall

    %DateTime{
      calendar: calendar,
      year: year,
      month: month,
      day: day,
      hour: hour,
      minute: minute,
      second: second,
      microsecond: microsecond,
      time_zone: time_zone,
      std_offset: std_offset,
      utc_offset: utc_offset,
      zone_abbr: zone_abbr
    }
  end
end

defmodule ExNative.Native.CalendarConversion do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def inspect_suffix(Calendar.ISO), do: ""
  def inspect_suffix(calendar), do: <<" ", Kernel.inspect(calendar)::binary>>

  def require_datetime_unit!(:second), do: :ok
  def require_datetime_unit!(:millisecond), do: :ok
  def require_datetime_unit!(:microsecond), do: :ok
  def require_datetime_unit!(:nanosecond), do: :ok
  def require_datetime_unit!(unit) when is_integer(unit), do: :ok

  def require_datetime_unit!(unit) do
    message = <<"unsupported time unit. Expected :day, :hour, :minute, :second, :millisecond, ",
      ":microsecond, :nanosecond, or a positive integer, got ", Kernel.inspect(unit)::binary>>
    :erlang.error(ArgumentError.exception(message))
  end

  def convert_fields(%{calendar: calendar, year: year, month: month, day: day, hour: hour,
      minute: minute, second: second, microsecond: microsecond}, calendar) do
    {:ok, {year, month, day, hour, minute, second, microsecond}}
  end

  def convert_fields(%{calendar: source, microsecond: {_, precision}} = datetime, target) do
    case Calendar.compatible_calendars?(source, target) do
      true ->
        iso = to_iso_days(datetime)
        {year, month, day, hour, minute, second, {microsecond, _}} =
          :exnative_bif.calendar_from_iso_days(target, iso)

        {:ok, {year, month, day, hour, minute, second, {microsecond, precision}}}

      false ->
        {:error, :incompatible_calendars}
    end
  end

  def to_iso_days(%{calendar: calendar, year: year, month: month, day: day, hour: hour,
      minute: minute, second: second, microsecond: microsecond}) do
    :exnative_bif.calendar_to_iso_days(calendar, year, month, day, hour, minute, second, microsecond)
  end
end

defmodule ExNative.Std.Calendar.UTCOnlyTimeZoneDatabase do
  @moduledoc false

  def time_zone_periods_from_wall_datetime(_wall, zone), do: period(zone)
  def time_zone_period_from_utc_iso_days(_days, zone), do: period(zone)

  defp period("Etc/UTC"), do: {:ok, %{utc_offset: 0, std_offset: 0, zone_abbr: "UTC"}}
  defp period(_zone), do: {:error, :utc_only_time_zone_database}
end

defmodule ExNative.Std.Calendar do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def truncate(fraction, :microsecond), do: fraction
  def truncate({microsecond, precision}, :millisecond), do: {div(microsecond, 1_000) * 1_000, min(precision, 3)}
  def truncate(_fraction, :second), do: {0, 0}

  def compatible_calendars?(calendar, calendar), do: true

  def compatible_calendars?(left, right) do
    :exnative_bif.calendar_day_rollover(left) == :exnative_bif.calendar_day_rollover(right)
  end

  def get_time_zone_database, do: Application.fetch_env!(:elixir, :time_zone_database)

  def put_time_zone_database(database) when is_atom(database) do
    Application.put_env(:elixir, :time_zone_database, database)
  end
end
