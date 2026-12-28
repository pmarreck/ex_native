defmodule ExNative.Std.Date do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  @compile {:no_warn_undefined, ExNative.Native.CalendarConversion}
  @compile {:no_warn_undefined, ExNative.Native.CalendarDurationInput}
  @compile {:no_warn_undefined, ExNative.Native.CalendarDateRange}
  @compile {:no_warn_undefined, ExNative.Native.CalendarUnix}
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

  def range(%{calendar: calendar} = first, %{calendar: calendar} = last) do
    ExNative.Native.CalendarDateRange.build(first, last)
  end

  def range(%{calendar: _, year: _, month: _, day: _}, %{calendar: _, year: _, month: _, day: _}) do
    :erlang.error(ArgumentError.exception("both dates must have matching calendars"))
  end

  def range(%{calendar: calendar} = first, %{calendar: calendar} = last, step)
      when :erlang.andalso(is_integer(step), step != 0) do
    ExNative.Native.CalendarDateRange.build(first, last, step)
  end

  def range(%{calendar: _, year: _, month: _, day: _} = first, %{calendar: _, year: _, month: _, day: _} = last, step) do
    message = <<"both dates must have matching calendar and the step must be a non-zero integer, got: ",
      inspect_calendar_input(first)::binary, ", ", inspect_calendar_input(last)::binary, ", ",
      String.Chars.to_string(step)::binary>>
    :erlang.error(ArgumentError.exception(message))
  end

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

  def shift(%{calendar: calendar} = date, duration) do
    {year, month, day} = date_fields(date)
    shifted = :exnative_bif.calendar_shift_date(calendar, year, month, day, __duration__!(duration))
    build_date(shifted, calendar)
  end

  def __duration__!(duration), do: ExNative.Native.CalendarDurationInput.normalize(duration, :date)

  def day_of_week(date), do: day_of_week(date, :default)

  def day_of_week(%{calendar: calendar, year: year, month: month, day: day}, starting_on) do
    {weekday, _, _} = :exnative_bif.calendar_day_of_week(calendar, year, month, day, starting_on)
    weekday
  end

  def day_of_year(%{calendar: calendar, year: year, month: month, day: day}),
    do: :exnative_bif.calendar_day_of_year(calendar, year, month, day)

  def quarter_of_year(%{calendar: calendar, year: year, month: month, day: day}),
    do: :exnative_bif.calendar_quarter_of_year(calendar, year, month, day)

  def year_of_era(%{calendar: calendar, year: year, month: month, day: day}),
    do: :exnative_bif.calendar_year_of_era(calendar, year, month, day)

  def day_of_era(%{calendar: calendar, year: year, month: month, day: day}),
    do: :exnative_bif.calendar_day_of_era(calendar, year, month, day)

  def days_in_month(%{calendar: calendar, year: year, month: month}),
    do: :exnative_bif.calendar_days_in_month(calendar, year, month)

  def months_in_year(%{calendar: calendar, year: year}),
    do: :exnative_bif.calendar_months_in_year(calendar, year)

  def leap_year?(%{calendar: calendar, year: year}),
    do: :exnative_bif.calendar_leap_year(calendar, year)

  def beginning_of_month(%{calendar: calendar, year: year, month: month}),
    do: build_date({year, month, 1}, calendar)

  def end_of_month(%{calendar: calendar, year: year, month: month} = date),
    do: build_date({year, month, days_in_month(date)}, calendar)

  def beginning_of_week(date), do: beginning_of_week(date, :default)

  def beginning_of_week(%{calendar: Calendar.ISO} = date, starting_on),
    do: iso_week_boundary(date, starting_on, 1)

  def beginning_of_week(%{calendar: calendar, year: year, month: month, day: day} = date, starting_on) do
    {weekday, first, _} = :exnative_bif.calendar_day_of_week(calendar, year, month, day, starting_on)
    week_boundary(date, {year, month, day}, calendar, weekday, first)
  end

  def end_of_week(date), do: end_of_week(date, :default)

  def end_of_week(%{calendar: Calendar.ISO} = date, starting_on),
    do: iso_week_boundary(date, starting_on, 7)

  def end_of_week(%{calendar: calendar, year: year, month: month, day: day} = date, starting_on) do
    {weekday, _, last} = :exnative_bif.calendar_day_of_week(calendar, year, month, day, starting_on)
    week_boundary(date, {year, month, day}, calendar, weekday, last)
  end

  defp iso_week_boundary(%{year: year, month: month, day: day}, starting_on, boundary) do
    iso_days = Calendar.ISO.date_to_iso_days(year, month, day)
    weekday = Calendar.ISO.iso_days_to_day_of_week(iso_days, starting_on)

    case boundary - weekday do
      0 -> build_date({year, month, day}, Calendar.ISO)
      difference -> build_date(Calendar.ISO.date_from_iso_days(iso_days + difference), Calendar.ISO)
    end
  end

  defp week_boundary(_date, fields, calendar, day, day), do: build_date(fields, calendar)
  defp week_boundary(date, _fields, _calendar, day, boundary), do: add(date, boundary - day)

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

  def from_gregorian_days(days), do: from_gregorian_days(days, Calendar.ISO)

  def from_gregorian_days(days, calendar) when is_integer(days) do
    from_iso_days({days, {0, 86_400}}, calendar)
  end

  def to_gregorian_days(date) do
    {days, _} = to_iso_days(date)
    days
  end

  def from_erl(tuple), do: from_erl(tuple, Calendar.ISO)

  def from_erl({year, month, day}, calendar) do
    case new(year, month, day) do
      {:ok, %Date{} = date} ->
        case convert(date, calendar) do
          {:ok, %Date{} = converted} -> {:ok, converted}
          {:error, :incompatible_calendars} -> {:error, :incompatible_calendars}
        end

      {:error, :invalid_date} -> {:error, :invalid_date}
    end
  end

  def from_erl!(tuple), do: from_erl!(tuple, Calendar.ISO)

  def from_erl!(tuple, calendar) do
    case from_erl(tuple, calendar) do
      {:ok, %Date{} = date} ->
        date

      {:error, reason} ->
        message = <<"cannot convert ", Kernel.inspect(tuple)::binary,
          " to date, reason: ", Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def to_erl(date), do: date_fields(convert!(date, Calendar.ISO))

  def utc_today, do: utc_today(Calendar.ISO)

  def utc_today(Calendar.ISO) do
    {year, month, day, _, _, _, _} = ExNative.Native.CalendarUnix.utc_fields(:native)
    build_date({year, month, day}, Calendar.ISO)
  end

  def utc_today(calendar) do
    %{year: year, month: month, day: day} = DateTime.utc_now(calendar)
    build_date({year, month, day}, calendar)
  end

  def to_string(%{calendar: calendar, year: year, month: month, day: day}) do
    :exnative_bif.calendar_date_to_string(calendar, year, month, day)
  end

  def from_iso8601(text), do: from_iso8601(text, Calendar.ISO)

  def from_iso8601(text, calendar) do
    case Calendar.ISO.parse_date(text) do
      {:ok, fields} -> convert(build_date(fields, Calendar.ISO), calendar)
      {:error, reason} -> {:error, reason}
    end
  end

  def from_iso8601!(text), do: from_iso8601!(text, Calendar.ISO)

  def from_iso8601!(text, calendar) do
    case from_iso8601(text, calendar) do
      {:ok, date} -> date
      {:error, reason} ->
        message = <<"cannot parse ", Kernel.inspect(text)::binary,
          " as date, reason: ", Kernel.inspect(reason)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  def to_iso8601(date), do: to_iso8601(date, :extended)

  def to_iso8601(%{calendar: Calendar.ISO} = date, format)
      when format == :extended when format == :basic do
    iso_text(date, format)
  end

  def to_iso8601(%{calendar: _} = date, format) when format == :extended when format == :basic do
    iso_text(convert!(date, Calendar.ISO), :extended)
  end

  defp iso_text(%{year: year, month: month, day: day}, format) do
    Calendar.ISO.date_to_string(year, month, day, format)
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
      %Date{} = date -> ExNative.Native.CalendarDateInspect.render(date)
      value -> Kernel.inspect(value, custom_options: [sort_maps: true])
    end
  end
end

defmodule ExNative.Std.String.Chars.Date do
  @moduledoc false

  def to_string(value), do: Date.to_string(value)
end

defmodule ExNative.Native.CalendarDateInspect do
  @moduledoc false
  @compile {:no_warn_undefined, ExNative.Native.CalendarConversion}

  def render(%{calendar: Calendar.ISO, year: year, month: month, day: day})
      when year < -9_999 when year > 9_999 do
    <<"Date.new!(", :erlang.integer_to_binary(year)::binary, ", ",
      :erlang.integer_to_binary(month)::binary, ", ", :erlang.integer_to_binary(day)::binary, ")">>
  end

  def render(%{calendar: calendar} = date) do
    suffix = ExNative.Native.CalendarConversion.inspect_suffix(calendar)
    <<"~D[", Date.to_string(date)::binary, suffix::binary, "]">>
  end
end
