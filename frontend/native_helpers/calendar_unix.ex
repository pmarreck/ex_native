defmodule ExNative.Native.CalendarUnix do
  @moduledoc false

  def universaltime do
    :erlang.posixtime_to_universaltime(:os.system_time(:second))
  end

  def universal_time do
    universaltime()
  end

  def system_time_to_universal_time(value, unit) do
    utc_datetime(:erlang.convert_time_unit(value, unit, :second))
  end

  def system_time_to_local_time(value, unit) do
    utc = system_time_to_universal_time(value, unit)
    :erlang.universaltime_to_localtime(utc)
  end

  defp utc_datetime(seconds) when seconds >= -62_167_219_200 do
    # Reuse the ERTS conversion within one Gregorian cycle. The calendar
    # API also accepts Gregorian years beyond the ERTS primitive's range.
    seconds_in_cycle = 146_097 * 86_400
    cycle = Integer.floor_div(seconds - 946_684_800, seconds_in_cycle)
    {{year, month, day}, time} =
      :erlang.posixtime_to_universaltime(seconds - cycle * seconds_in_cycle)
    {{year + cycle * 400, month, day}, time}
  end

  def utc_fields(unit) do
    {:ok, {year, month, day}, {hour, minute, second}, {value, precision}} =
      from_unix(System.os_time(unit), unit)

    {year, month, day, hour, minute, second, {value, precision}}
  end

  def from_unix(value, unit) when is_integer(value) do
    total = System.convert_time_unit(value, unit, :microsecond)
    min_total = -377_705_116_800_000_000
    max_total = 253_402_300_799_999_999

    case {total >= min_total, total <= max_total} do
      {true, true} ->
        seconds = :erlang.convert_time_unit(total, :microsecond, :second)
        micros = total - seconds * 1_000_000

        # Moving by whole Gregorian cycles keeps all ISO dates within
        # the range where the ERTS primitive reports normal civil dates.
        cycles = 32
        shifted = seconds + cycles * 146_097 * 86_400
        {{year, month, day}, clock} =
          :erlang.posixtime_to_universaltime(shifted)

        {:ok, {year - cycles * 400, month, day}, clock, {micros, precision(unit)}}

      _ ->
        {:error, :invalid_unix_time}
    end
  end

  defp precision(unit) do
    case System.convert_time_unit(1, :second, unit) do
      1 -> 0
      10 -> 1
      100 -> 2
      1_000 -> 3
      10_000 -> 4
      100_000 -> 5
      _ -> 6
    end
  end
end
