defmodule ExNative.Native.CalendarISOText do
  @moduledoc false

  def parse_date(text, format) do
    {unsigned, sign} = strip_year_sign(text)

    with {year, month, day} <- date_numbers(unsigned, format),
         year = year * sign do
      case Calendar.ISO.valid_date?(year, month, day) do
        true -> {:ok, {year, month, day}}
        false -> {:error, :invalid_date}
      end
    else
      :error -> {:error, :invalid_format}
    end
  end

  defp strip_year_sign(<<?-, tail::binary>>), do: {tail, -1}
  defp strip_year_sign(<<?+, tail::binary>>), do: {tail, 1}
  defp strip_year_sign(text), do: {text, 1}

  defp date_numbers(<<a, b, c, d, ?-, e, f, ?-, g, h>>, :extended),
    do: date_numbers(a, b, c, d, e, f, g, h)

  defp date_numbers(<<a, b, c, d, e, f, g, h>>, :basic),
    do: date_numbers(a, b, c, d, e, f, g, h)

  defp date_numbers(_text, _format), do: :error

  defp date_numbers(a, b, c, d, e, f, g, h) do
    century = decimal_pair(a, b)
    year = decimal_pair(c, d)
    month = decimal_pair(e, f)
    day = decimal_pair(g, h)

    case {century >= 0, year >= 0, month >= 0, day >= 0} do
      {true, true, true, true} -> {century * 100 + year, month, day}
      _ -> :error
    end
  end

  def parse_time(text, format) do
    body =
      case text do
        <<?T, tail::binary>> -> tail
        _ -> text
      end

    with {{hour, minute, second, microsecond}, _offset, _explicit} <- read_clock(body, format) do
      case valid_clock?(hour, minute, second) do
        true -> {:ok, {hour, minute, second, microsecond}}
        false -> {:error, :invalid_time}
      end
    else
      _ -> {:error, :invalid_format}
    end
  end

  def parse_naive_datetime(text, format) do
    case parse_datetime(text, format) do
      {:ok, fields, _, _} -> {:ok, fields}
      {:error, reason} -> {:error, reason}
    end
  end

  def parse_utc_datetime(text, format) do
    case parse_datetime(text, format) do
      {:ok, _, _, false} ->
        {:error, :missing_offset}

      {:ok, {year, month, day, hour, minute, second, {value, precision}}, offset, true} ->
        fields = utc_fields({year, month, day}, {hour, minute, second}, {value, precision}, offset)
        {:ok, fields, offset}

      {:error, reason} ->
        {:error, reason}
    end
  end

  defp parse_datetime(text, format) do
    {unsigned, sign} = strip_year_sign(text)

    with {date, clock} <- split_datetime(unsigned, format),
         {year, month, day} <- date_numbers(date, format),
         {{hour, minute, second, {value, precision}}, offset, explicit} <- read_clock(clock, format) do
      year = year * sign

      case {Calendar.ISO.valid_date?(year, month, day), valid_clock?(hour, minute, second)} do
        {false, _} -> {:error, :invalid_date}
        {true, false} -> {:error, :invalid_time}
        {true, true} -> {:ok, {year, month, day, hour, minute, second, {value, precision}}, offset, explicit}
      end
    else
      :error -> {:error, :invalid_format}
    end
  end

  defp split_datetime(<<date::binary-size(10), separator, clock::binary>>, :extended)
      when separator == ?T when separator == ?\s,
      do: {date, clock}

  defp split_datetime(<<date::binary-size(8), separator, clock::binary>>, :basic)
      when separator == ?T when separator == ?\s,
      do: {date, clock}

  defp split_datetime(_text, _format), do: :error

  defp utc_fields({year, month, day}, {hour, minute, second}, fraction, 0) do
    {year, month, day, hour, minute, second, fraction}
  end

  defp utc_fields(date, {hour, minute, second}, fraction, offset) do
    seconds = hour * 3_600 + minute * 60 + second - offset
    day_delta = Integer.floor_div(seconds, 86_400)
    seconds_in_day = seconds - day_delta * 86_400
    {year, month, day} = shift_date(date, day_delta)
    {year, month, day, div(seconds_in_day, 3_600), rem(div(seconds_in_day, 60), 60),
      rem(seconds_in_day, 60), fraction}
  end

  defp shift_date(date, 0), do: date
  defp shift_date(date, days), do: Calendar.ISO.shift_days(date, days)

  defp read_clock(body, format) do
    with {hour, minute, second, suffix} <- clock_numbers(body, format),
         {{value, precision}, suffix} <- read_fraction(suffix),
         {:ok, offset, explicit} <- read_offset(suffix) do
      {{hour, minute, second, {value, precision}}, offset, explicit}
    else
      :error -> :error
    end
  end

  defp valid_clock?(hour, minute, second), do: {hour <= 23, minute <= 59, second <= 59} == {true, true, true}

  defp clock_numbers(<<a, b, ?:, c, d, ?:, e, f, rest::binary>>, :extended),
    do: clock_numbers(a, b, c, d, e, f, rest)

  defp clock_numbers(<<a, b, c, d, e, f, rest::binary>>, :basic),
    do: clock_numbers(a, b, c, d, e, f, rest)

  defp clock_numbers(_text, _format), do: :error

  defp clock_numbers(a, b, c, d, e, f, rest) do
    hour = decimal_pair(a, b)
    minute = decimal_pair(c, d)
    second = decimal_pair(e, f)

    case {hour >= 0, minute >= 0, second >= 0} do
      {true, true, true} -> {hour, minute, second, rest}
      _ -> :error
    end
  end

  defp decimal_pair(first, second)
      when {first >= ?0, first <= ?9, second >= ?0, second <= ?9} == {true, true, true, true},
      do: (first - ?0) * 10 + (second - ?0)

  # Keep the distinction between malformed decimal fields and numeric values outside the calendar range.
  defp decimal_pair(_first, _second), do: -1

  def read_fraction(<<separator, rest::binary>>) when separator == ?. when separator == ?, do
    fraction_digits(rest, 0, 0, 100_000)
  end

  def read_fraction(rest), do: {{0, 0}, rest}

  defp fraction_digits(<<byte, rest::binary>>, value, precision, weight)
      when {byte >= ?0, byte <= ?9} == {true, true} do
    fraction_digits(rest, value + (byte - ?0) * weight, min(precision + 1, 6), div(weight, 10))
  end

  defp fraction_digits(_rest, _value, 0, _weight), do: :error
  defp fraction_digits(rest, value, precision, _weight), do: {{value, precision}, rest}

  defp read_offset(""), do: {:ok, 0, false}
  defp read_offset("Z"), do: {:ok, 0, true}
  defp read_offset("-00:00"), do: :error

  defp read_offset(<<sign, a, b, ?:, c, d>>), do: read_offset(sign, a, b, c, d)
  defp read_offset(<<sign, a, b, c, d>>), do: read_offset(sign, a, b, c, d)
  defp read_offset(<<sign, a, b>>), do: read_offset(sign, a, b, ?0, ?0)
  defp read_offset(_text), do: :error

  defp read_offset(sign, a, b, c, d) when sign == ?+ when sign == ?- do
    hour = decimal_pair(a, b)
    minute = decimal_pair(c, d)

    case {hour >= 0, hour <= 23, minute >= 0, minute <= 59} do
      {true, true, true, true} ->
        multiplier = case sign do
          ?+ -> 1
          ?- -> -1
        end

        {:ok, multiplier * (hour * 3_600 + minute * 60), true}

      _ ->
        :error
    end
  end

  defp read_offset(_sign, _a, _b, _c, _d), do: :error
end
