defmodule ExNative.Std.Date do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  @compile {:no_warn_undefined, ExNative.Native.CalendarConversion}
  import Kernel, except: [to_string: 1]

  def new(year, month, day), do: new(year, month, day, Calendar.ISO)

  def new(year, month, day, calendar) do
    case :exnative_bif.calendar_valid_date(calendar, year, month, day) do
      nil -> {:error, :invalid_date}
      false -> {:error, :invalid_date}
      _ -> {:ok, build_date({year, month, day}, calendar)}
    end
  end

  def new!(year, month, day), do: new!(year, month, day, Calendar.ISO)

  def new!(year, month, day, calendar) do
    case new(year, month, day, calendar) do
      {:ok, date} -> date
      {:error, :invalid_date} ->
        :erlang.error(ArgumentError.exception("cannot build date, reason: :invalid_date"))
    end
  end

  def compare(%{calendar: calendar} = left, %{calendar: calendar} = right) do
    order(date_fields(left), date_fields(right))
  end

  def compare(%{calendar: left_calendar} = left, %{calendar: right_calendar} = right) do
    case Calendar.compatible_calendars?(left_calendar, right_calendar) do
      true -> order(to_iso_days(left), to_iso_days(right))
      false ->
        message = <<"cannot compare ", inspect_calendar_input(left)::binary, " with ",
          inspect_calendar_input(right)::binary, ".\n\n",
          "This comparison would be ambiguous as their calendars have incompatible day rollover moments.\n",
          "Specify an exact time of day (using DateTime) to resolve this ambiguity\n">>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def before?(left, right), do: compare(left, right) == :lt
  def after?(left, right), do: compare(left, right) == :gt

  defp order(left, right) do
    case {left < right, left > right} do
      {true, false} -> :lt
      {false, true} -> :gt
      _ -> :eq
    end
  end

  def add(%{calendar: Calendar.ISO} = date, days) do
    build_date(Calendar.ISO.shift_days(date_fields(date), days), Calendar.ISO)
  end

  def add(%{calendar: calendar} = date, days) do
    {original, fraction} = to_iso_days(date)
    from_iso_days({original + days, fraction}, calendar)
  end

  def diff(%{calendar: left_calendar} = left, %{calendar: right_calendar} = right) do
    case Calendar.compatible_calendars?(left_calendar, right_calendar) do
      true ->
        {left_days, _} = to_iso_days(left)
        {right_days, _} = to_iso_days(right)
        left_days - right_days

      false ->
        message = <<"cannot calculate the difference between ", inspect_calendar_input(left)::binary,
          " and ", inspect_calendar_input(right)::binary,
          " because their calendars are not compatible and thus the result would be ambiguous">>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def convert(%{calendar: calendar, year: year, month: month, day: day}, calendar) do
    {:ok, build_date({year, month, day}, calendar)}
  end

  def convert(%{calendar: source} = date, calendar) do
    case Calendar.compatible_calendars?(source, calendar) do
      true -> {:ok, from_iso_days(to_iso_days(date), calendar)}
      false -> {:error, :incompatible_calendars}
    end
  end

  def convert!(date, calendar) do
    case convert(date, calendar) do
      {:ok, converted} -> converted
      {:error, :incompatible_calendars} ->
        message = <<"cannot convert ", inspect_calendar_input(date)::binary,
          " to target calendar ", Kernel.inspect(calendar)::binary, ", reason: :incompatible_calendars">>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def to_iso_days(%{calendar: Calendar.ISO, year: year, month: month, day: day}) do
    {Calendar.ISO.date_to_iso_days(year, month, day), {0, 86_400_000_000}}
  end

  def to_iso_days(%{calendar: calendar, year: year, month: month, day: day}) do
    :exnative_bif.calendar_to_iso_days(calendar, year, month, day, 0, 0, 0, {0, 0})
  end

  def to_string(%{calendar: calendar, year: year, month: month, day: day}) do
    :exnative_bif.calendar_date_to_string(calendar, year, month, day)
  end

  defp from_iso_days({days, _}, Calendar.ISO) do
    build_date(Calendar.ISO.date_from_iso_days(days), Calendar.ISO)
  end

  defp from_iso_days(days, calendar) do
    {year, month, day, _, _, _, _} = :exnative_bif.calendar_from_iso_days(calendar, days)
    build_date({year, month, day}, calendar)
  end

  defp date_fields(%{year: year, month: month, day: day}), do: {year, month, day}

  defp build_date({year, month, day}, calendar) do
    %Date{calendar: calendar, year: year, month: month, day: day}
  end

  defp inspect_calendar_input(input) do
    case input do
      %Date{} = date -> inspect_date(date)
      value -> Kernel.inspect(value, custom_options: [sort_maps: true])
    end
  end

  defp inspect_date(%{calendar: Calendar.ISO, year: year, month: month, day: day})
      when year < -9_999 when year > 9_999 do
    <<"Date.new!(", :erlang.integer_to_binary(year)::binary, ", ",
      :erlang.integer_to_binary(month)::binary, ", ", :erlang.integer_to_binary(day)::binary, ")">>
  end

  defp inspect_date(%{calendar: calendar} = date) do
    suffix = ExNative.Native.CalendarConversion.inspect_suffix(calendar)
    <<"~D[", to_string(date)::binary, suffix::binary, "]">>
  end
end
