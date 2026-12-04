defmodule NativeMidnightCalendar do
  def day_rollover_relative_to_midnight_utc do
    IO.puts("midnight")
    {0, 1}
  end
end

defmodule NativeNoonCalendar do
  def day_rollover_relative_to_midnight_utc do
    IO.puts("noon")
    {1, 2}
  end
end

defmodule NativeOtherFractionCalendar do
  def day_rollover_relative_to_midnight_utc do
    IO.puts("other fraction")
    {0, 2}
  end
end

defmodule NativeNoRolloverCalendar do
  def name, do: :no_rollover
end

defmodule NativeCalendarCompatibilityContract do
  def main do
    IO.inspect(Calendar.compatible_calendars?(Calendar.ISO, Calendar.ISO))
    IO.inspect(Calendar.compatible_calendars?(:missing_calendar, :missing_calendar))

    for {left, right} <- [{Calendar.ISO, NativeMidnightCalendar},
                           {NativeMidnightCalendar, NativeNoonCalendar},
                           {NativeOtherFractionCalendar, Calendar.ISO},
                           {NativeNoonCalendar, NativeNoonCalendar},
                           {NativeMidnightCalendar, NativeNoRolloverCalendar}] do
      IO.inspect(compare(left, right))
    end

    IO.puts("completed")
  end

  def missing_rollover do
    Calendar.compatible_calendars?(NativeMidnightCalendar, NativeNoRolloverCalendar)
  end

  defp compare(left, right) do
    Calendar.compatible_calendars?(left, right)
  rescue
    _error in UndefinedFunctionError -> :undefined_rollover
  end
end
