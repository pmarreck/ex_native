defmodule ExNative.Native.CalendarISOIodata do
  @moduledoc false
  @compile {:no_warn_undefined, ExNative.Native.CalendarISOFormat}

  def date(year, month, day, format) do
    fields(decimal(year, 4), decimal(month, 2), decimal(day, 2), format, ?-)
  end

  def time(hour, minute, second, {_, 0}, format), do: clock(hour, minute, second, format)

  def time(hour, minute, second, {value, precision}, format) do
    divisor = elem({1, 100_000, 10_000, 1_000, 100, 10, 1}, precision)
    digits = decimal(div(value, divisor), precision)
    [clock(hour, minute, second, format), ?. | digits]
  end

  def offset(0, 0, "Etc/UTC", _format), do: ?Z

  def offset(utc, std, _zone, format) do
    {sign, hour, minute} = ExNative.Native.CalendarISOFormat.offset_components(utc, std)
    hour = decimal(hour, 2)
    minute = decimal(minute, 2)

    case format do
      :extended -> [sign, hour, ?: | minute]
      :basic -> [sign, hour | minute]
    end
  end

  def zone("Etc/UTC", _abbreviation), do: []
  def zone(zone, abbreviation), do: [?\s, abbreviation, ?\s | zone]

  defp clock(hour, minute, second, format) do
    fields(decimal(hour, 2), decimal(minute, 2), decimal(second, 2), format, ?:)
  end

  defp fields(first, second, last, :basic, _separator), do: [first, second | last]
  defp fields(first, second, last, :extended, separator), do: [first, separator, second, separator | last]

  defp decimal(value, width) do
    {negative?, zeroes, suffix} = ExNative.Native.CalendarISOFormat.decimal_components(value, width)

    case {negative?, zeroes} do
      {false, ""} -> suffix
      {false, zeroes} -> [zeroes | suffix]
      {true, ""} -> [?- | suffix]
      {true, zeroes} -> [?-, zeroes | suffix]
    end
  end
end
