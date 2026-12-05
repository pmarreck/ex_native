defmodule ExNative.Native.CalendarZonedConstruction do
  @moduledoc false
  @compile {:no_warn_undefined, ExNative.Native.CalendarConversion}
  @compile {:no_warn_undefined, ExNative.Native.CalendarDateInspect}
  @compile {:no_warn_undefined, ExNative.Native.CalendarNaiveInspect}
  alias ExNative.Native.CalendarConversion

  def raise_conflict!(kind, first, last, zone, input) do
    prefix = describe(input)
    first = CalendarConversion.inspect_datetime(first)
    last = CalendarConversion.inspect_datetime(last)
    message = <<prefix::binary, " because such ", conflict(kind, zone)::binary,
      " between ", first::binary, " and ", last::binary>>
    :erlang.error(ArgumentError.exception(message))
  end

  def raise_reason!(reason, input) do
    message = <<describe(input)::binary, ", reason: ", Kernel.inspect(reason, custom_options: [sort_maps: true])::binary>>
    :erlang.error(ArgumentError.exception(message))
  end

  defp conflict(:ambiguous, zone),
    do: <<"instant is ambiguous in time zone ", zone::binary, " as there is an overlap">>

  defp conflict(:gap, zone),
    do: <<"instant does not exist in time zone ", zone::binary, " as there is a gap">>

  defp describe({:date_and_time, %Date{} = date, %Time{calendar: calendar} = time}) do
    date = ExNative.Native.CalendarDateInspect.render(date)
    clock = Time.to_string(time)
    suffix = CalendarConversion.inspect_suffix(calendar)
    <<"cannot build datetime with ", date::binary, " and ~T[", clock::binary, suffix::binary, "]">>
  end

  defp describe({:wall, wall}) do
    <<"cannot convert ", describe_wall(wall)::binary, " to datetime">>
  end

  defp describe_wall(%NaiveDateTime{} = wall), do: ExNative.Native.CalendarNaiveInspect.render(wall)
  defp describe_wall(%DateTime{} = datetime), do: CalendarConversion.inspect_datetime(datetime)
  defp describe_wall(wall), do: Kernel.inspect(wall, custom_options: [sort_maps: true])
end
