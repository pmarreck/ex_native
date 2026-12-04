defmodule ExNative.Std.Calendar.ISO do
  @moduledoc false

  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def iso_days_to_beginning_of_day({days, _}), do: {days, {0, 86_400_000_000}}
  def iso_days_to_end_of_day({days, _}), do: {days, {86_399_999_999, 86_400_000_000}}

  def iso_days_to_unit({days, {numerator, denominator}}, unit) do
    fraction_microseconds = div(numerator * 86_400_000_000, denominator)
    System.convert_time_unit(days * 86_400_000_000 + fraction_microseconds, :microsecond, unit)
  end

  def time_unit_to_precision(:second), do: 0
  def time_unit_to_precision(:millisecond), do: 3
  def time_unit_to_precision(:microsecond), do: 6
  def time_unit_to_precision(:nanosecond), do: 6
  def time_unit_to_precision(unit) when is_integer(unit), do: 6

  def shift_time_unit({_, _} = days, amount, unit)
      when is_integer(unit) when unit === :second when unit === :millisecond
      when unit === :microsecond when unit === :nanosecond do
    shift_iso_days(days, amount, unit)
  end

  def shift_time_unit({hour, minute, second, microsecond}, amount, unit)
      when is_integer(unit) when unit === :second when unit === :millisecond
      when unit === :microsecond when unit === :nanosecond do
    {amount, precision} = shifted_amount(amount, microsecond)
    days = {0, time_to_day_fraction(hour, minute, second, microsecond)}
    {_, fraction} = shift_iso_days(days, amount, unit)
    {hour, minute, second, {microsecond, _}} = time_from_day_fraction(fraction)
    {hour, minute, second, {microsecond, precision}}
  end

  def shift_time_unit({year, month, day, hour, minute, second, microsecond}, amount, unit)
      when is_integer(unit) when unit === :second when unit === :millisecond
      when unit === :microsecond when unit === :nanosecond do
    {amount, precision} = shifted_amount(amount, microsecond)
    days = naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond)
    shifted_days = shift_iso_days(days, amount, unit)
    {year, month, day, hour, minute, second, {microsecond, _}} =
      naive_datetime_from_iso_days(shifted_days)

    {year, month, day, hour, minute, second, {microsecond, precision}}
  end

  defp shifted_amount({0, _}, {_, precision}), do: {0, precision}
  defp shifted_amount({_, _} = amount, {_, _}), do: amount
  defp shifted_amount(amount, {_, precision}), do: {amount, precision}

  defp shift_iso_days(days, amount, unit) do
    ticks_per_day = System.convert_time_unit(86_400, :second, unit)
    add_day_fraction_to_iso_days(days, amount, ticks_per_day)
  end

  def add_day_fraction_to_iso_days({days, {parts, width}}, added_parts, width) do
    normalize_day_fraction(days, parts + added_parts, width)
  end

  def add_day_fraction_to_iso_days({days, {parts, width}}, added_parts, added_width) do
    shared_factor = Integer.gcd(width, added_width)
    left_scale = div(added_width, shared_factor)
    right_scale = div(width, shared_factor)
    normalize_day_fraction(days, parts * left_scale + added_parts * right_scale, width * left_scale)
  end

  defp normalize_day_fraction(days, parts, width) do
    day = days + div(parts, width)
    fraction = rem(parts, width)

    case fraction < 0 do
      true -> {day - 1, {fraction + width, width}}
      false -> {day, {fraction, width}}
    end
  end

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    {date_to_iso_days(year, month, day), time_to_day_fraction(hour, minute, second, microsecond)}
  end

  def naive_datetime_from_iso_days({days, fraction}) do
    {year, month, day} = date_from_iso_days(days)
    {hour, minute, second, microsecond} = time_from_day_fraction(fraction)
    {year, month, day, hour, minute, second, microsecond}
  end

  def date_to_iso_days(year, month, day) do
    ensure_day_in_month!(year, month, day)
    # A complete Gregorian cycle from 2000 keeps the raw UTC primitive
    # in its supported positive-year range, even for arbitrary ISO years.
    cycle = Integer.floor_div(year - 2_000, 400)
    cycle_year = year - cycle * 400
    seconds = :erlang.universaltime_to_posixtime({{cycle_year, month, day}, {0, 0, 0}})
    div(seconds - 946_684_800, 86_400) + cycle * 146_097 + 730_485
  end

  def date_from_iso_days(days) do
    relative = days - 730_485
    cycle = Integer.floor_div(relative, 146_097)
    offset = relative - cycle * 146_097
    {{year, month, day}, _clock} = :erlang.posixtime_to_universaltime(946_684_800 + offset * 86_400)
    {year + cycle * 400, month, day}
  end

  def shift_days({year, month, day}, amount) do
    date_from_iso_days(date_to_iso_days(year, month, day) + amount)
  end

  def valid_date?(year, month, day)
      when {is_integer(year), is_integer(month), is_integer(day)} == {true, true, true} do
    case {month >= 1, month <= 12, day >= 1} do
      {true, true, true} -> day <= days_in_month(year, month)
      _ -> false
    end
  end

  def date_to_string(year, month, day), do: date_to_string(year, month, day, :extended)

  def date_to_string(year, month, day, format) do
    {separator, _} = separators(format)
    date_digits(year, month, day, separator)
  end

  def days_in_month(year, 1) when is_integer(year), do: 31

  def days_in_month(year, 2) when is_integer(year) do
    case {rem(year, 4), rem(year, 100), rem(year, 400)} do
      {_, _, 0} -> 29
      {0, 0, _} -> 28
      {0, _, _} -> 29
      _ -> 28
    end
  end

  def days_in_month(year, 3) when is_integer(year), do: 31
  def days_in_month(year, 4) when is_integer(year), do: 30
  def days_in_month(year, 5) when is_integer(year), do: 31
  def days_in_month(year, 6) when is_integer(year), do: 30
  def days_in_month(year, 7) when is_integer(year), do: 31
  def days_in_month(year, 8) when is_integer(year), do: 31
  def days_in_month(year, 9) when is_integer(year), do: 30
  def days_in_month(year, 10) when is_integer(year), do: 31
  def days_in_month(year, 11) when is_integer(year), do: 30
  def days_in_month(year, 12) when is_integer(year), do: 31

  def time_to_day_fraction(hour, minute, second, {microsecond, _precision}) do
    seconds = hour * 3_600 + minute * 60 + second
    {seconds * 1_000_000 + microsecond, 86_400_000_000}
  end

  def time_from_day_fraction({0, _denominator}), do: {0, 0, 0, {0, 6}}

  def time_from_day_fraction({numerator, denominator}) do
    microseconds = div(numerator * 86_400_000_000, denominator)
    seconds = Integer.floor_div(microseconds, 1_000_000)
    {Integer.floor_div(seconds, 3_600), div(Integer.mod(seconds, 3_600), 60),
      Integer.mod(seconds, 60), {Integer.mod(microseconds, 1_000_000), 6}}
  end

  def naive_datetime_to_string(year, month, day, hour, minute, second, fraction) do
    naive_datetime_to_string(year, month, day, hour, minute, second, fraction, :extended)
  end

  def naive_datetime_to_string(year, month, day, hour, minute, second, fraction, format) do
    local_datetime_digits(year, month, day, hour, minute, second, fraction, separators(format))
  end

  def datetime_to_string(year, month, day, hour, minute, second, fraction, zone, abbreviation, utc, std) do
    datetime_to_string(year, month, day, hour, minute, second, fraction, zone, abbreviation, utc, std, :extended)
  end

  def datetime_to_string(year, month, day, hour, minute, second, fraction, zone, abbreviation, utc, std, format)
      when {is_binary(zone), is_binary(abbreviation), is_integer(utc), is_integer(std)} == {true, true, true, true} do
    {_, time_separator} = delimiters = separators(format)
    local = local_datetime_digits(year, month, day, hour, minute, second, fraction, delimiters)
    offset = offset_digits(utc, std, zone, time_separator)

    case zone do
      "Etc/UTC" -> <<local::binary, offset::binary>>
      _ -> <<local::binary, offset::binary, " ", abbreviation::binary, " ", zone::binary>>
    end
  end

  defp local_datetime_digits(year, month, day, hour, minute, second, fraction, {date_separator, time_separator}) do
    date = date_digits(year, month, day, date_separator)
    <<date::binary, " ", clock_digits(hour, 23)::binary, time_separator::binary,
      clock_digits(minute, 59)::binary, time_separator::binary, clock_digits(second, 59)::binary,
      fraction_digits(fraction)::binary>>
  end

  defp separators(:extended), do: {"-", ":"}
  defp separators(:basic), do: {"", ""}

  defp date_digits(year, month, day, separator)
      when {is_integer(year), is_integer(month), is_integer(day)} == {true, true, true} do
    <<padded_number(year, 4)::binary, separator::binary, padded_number(month, 2)::binary,
      separator::binary, padded_number(day, 2)::binary>>
  end

  defp clock_digits(value, last) when {is_integer(value), value >= 0, value <= last} == {true, true, true},
    do: padded_number(value, 2)

  defp fraction_digits({value, 0}) when {is_integer(value), value >= 0, value < 1_000_000} == {true, true, true},
    do: ""

  defp fraction_digits({value, precision})
      when {is_integer(value), value >= 0, value < 1_000_000, is_integer(precision), precision > 0, precision <= 6}
         == {true, true, true, true, true, true} do
    digits = :erlang.binary_part(padded_number(value, 6), 0, precision)
    <<".", digits::binary>>
  end

  defp offset_digits(0, 0, "Etc/UTC", _separator), do: "Z"

  defp offset_digits(utc, std, _zone, separator) do
    total = utc + std
    magnitude = abs(total)
    hour = div(magnitude, 3_600)
    minute = div(rem(magnitude, 3_600), 60)
    sign = case total < 0 do
      true -> "-"
      false -> "+"
    end

    <<sign::binary, padded_number(hour, 2)::binary, separator::binary, padded_number(minute, 2)::binary>>
  end

  defp ensure_day_in_month!(year, month, day) when is_integer(day) do
    case day < 1 do
      true -> invalid_date(year, month, day)
      false ->
        case day > days_in_month(year, month) do
          true -> invalid_date(year, month, day)
          false -> :ok
        end
    end
  end

  defp invalid_date(year, month, day) do
    message = <<"invalid date: ", padded_number(year, 4)::binary, "-",
      padded_number(month, 2)::binary, "-", padded_number(day, 2)::binary>>
    :erlang.error(ArgumentError.exception(message))
  end

  defp padded_number(value, width) do
    digits = :erlang.integer_to_binary(abs(value))
    padded =
      case width - byte_size(digits) do
        1 -> <<"0", digits::binary>>
        2 -> <<"00", digits::binary>>
        3 -> <<"000", digits::binary>>
        4 -> <<"0000", digits::binary>>
        5 -> <<"00000", digits::binary>>
        _ -> digits
      end

    case value < 0 do
      true -> <<"-", padded::binary>>
      false -> padded
    end
  end
end
