defmodule NativeUtcNowOffsetCalendar do
  def day_rollover_relative_to_midnight_utc, do: {0, 1}

  def naive_datetime_to_iso_days(year, month, day, hour, minute, second, microsecond) do
    Calendar.ISO.naive_datetime_to_iso_days(year - 400, month, day, hour, minute, second, microsecond)
  end

  def naive_datetime_from_iso_days(days) do
    {year, month, day, hour, minute, second, microsecond} =
      Calendar.ISO.naive_datetime_from_iso_days(days)

    {year + 400, month, day, hour, minute, second, microsecond}
  end
end

defmodule NativeUtcNowIncompatibleCalendar do
  def day_rollover_relative_to_midnight_utc, do: {1, 2}
end

defmodule NativeDateTimeUtcNowContract do
  def main do
    before = :os.system_time(:microsecond)
    default = DateTime.utc_now()
    shifted = DateTime.utc_now(NativeUtcNowOffsetCalendar)
    after_read = :os.system_time(:microsecond)
    observe(default, :microsecond, before, after_read)
    observe(shifted, :microsecond, before, after_read)

    for unit <- [:native, :second, :millisecond, :microsecond] do
      observed_unit = comparison_unit(unit)
      before = :os.system_time(observed_unit)
      iso = DateTime.utc_now(unit)
      other = DateTime.utc_now(unit, NativeUtcNowOffsetCalendar)
      after_read = :os.system_time(observed_unit)
      observe(iso, observed_unit, before, after_read)
      observe(other, observed_unit, before, after_read)
    end

    IO.inspect(invalid_unit(:nanosecond))
    IO.inspect(incompatible_calendar())
    IO.puts("completed")
  end

  defp comparison_unit(:native), do: :microsecond
  defp comparison_unit(unit), do: unit

  defp observe(datetime, unit, before, after_read) do
    {micros, precision} = datetime.microsecond
    micros_per_unit = System.convert_time_unit(1, unit, :microsecond)
    aligned = rem(micros, max(micros_per_unit, 1)) == 0
    value = DateTime.to_unix(datetime, unit)
    inside = {value >= min(before, after_read), value <= max(before, after_read)}
    IO.inspect({datetime.calendar, datetime.time_zone, datetime.zone_abbr, datetime.utc_offset,
      datetime.std_offset, precision, aligned, inside})
  end

  defp invalid_unit(unit) do
    DateTime.utc_now(unit, Calendar.ISO)
    :unexpected_success
  rescue
    _error in FunctionClauseError -> :invalid_current_time_unit
  end

  defp incompatible_calendar do
    DateTime.utc_now(:second, NativeUtcNowIncompatibleCalendar)
    :unexpected_success
  rescue
    _error in CaseClauseError -> :incompatible_calendar
  end
end
