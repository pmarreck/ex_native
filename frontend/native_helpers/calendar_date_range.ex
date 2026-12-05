defmodule ExNative.Native.CalendarDateRange do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  @compile {:no_warn_undefined, ExNative.Native.CalendarDateInspect}
  alias ExNative.Native.CalendarDateInspect

  def build(first, last) do
    {start, finish} = bounds(first, last)
    build(first, last, start, finish, inferred_step(start, finish))
  end

  def build(first, last, step) do
    {start, finish} = bounds(first, last)
    build(first, last, start, finish, step)
  end

  defp bounds(first, last) do
    {start, _} = Date.to_iso_days(first)
    {finish, _} = Date.to_iso_days(last)
    {start, finish}
  end

  defp build(first, last, start, finish, step) do
    %Date.Range{first: as_date(first), last: as_date(last), first_in_iso_days: start,
      last_in_iso_days: finish, step: step}
  end

  defp as_date(%Date{} = date) when map_size(date) == 5, do: date

  defp as_date(%{calendar: calendar, year: year, month: month, day: day}),
    do: %Date{calendar: calendar, year: year, month: month, day: day}

  defp inferred_step(first, last) when first <= last, do: 1

  defp inferred_step(_first, _last) do
    IO.puts(:stderr,
      "warning: a negative range was inferred for Date.range/2, call Date.range/3 instead with -1 as third argument")
    -1
  end

  def parameters(%{first_in_iso_days: first, last_in_iso_days: last, first: %{calendar: calendar}, step: step}),
    do: {first, last, step, calendar}

  def parameters(%{first_in_iso_days: first, last_in_iso_days: last, first: %{calendar: calendar}}) do
    case first <= last do
      true -> {first, last, 1, calendar}
      false -> {first, last, -1, calendar}
    end
  end

  def size(first, last, step) do
    case in_range?(first, last, step) do
      true -> div(last - first, step) + 1
      false -> 0
    end
  end

  def in_range?(current, last, step) when step > 0, do: current <= last
  def in_range?(current, last, _step), do: current >= last

  def date(days, calendar) do
    {year, month, day, _, _, _, _} = :exnative_bif.calendar_from_iso_days(calendar, {days, {0, 86_400_000_000}})
    %Date{calendar: calendar, year: year, month: month, day: day}
  end

  def take(range, amount) when :erlang.andalso(is_integer(amount), amount < 0),
    do: Enum.slice(range, amount, -amount)

  def take(range, amount) when is_integer(amount), do: Enum.slice(range, 0, amount)

  def render(%{first: first, last: last} = range) do
    from = CalendarDateInspect.render(first)
    to = CalendarDateInspect.render(last)
    {_, _, step, _} = parameters(range)

    case step do
      1 -> <<"Date.range(", from::binary, ", ", to::binary, ")">>
      _ -> <<"Date.range(", from::binary, ", ", to::binary, ", ", :erlang.integer_to_binary(step)::binary, ")">>
    end
  end
end

defmodule ExNative.Std.Enumerable.Date.Range do
  @moduledoc false
  alias ExNative.Native.CalendarDateRange, as: Dates

  def count(range) do
    {first, last, step, _calendar} = Dates.parameters(range)
    {:ok, Dates.size(first, last, step)}
  end

  def member?(range, %Date{calendar: calendar} = date) do
    {first, last, step, range_calendar} = Dates.parameters(range)

    case calendar == range_calendar do
      true ->
        {day, _fraction} = Date.to_iso_days(date)
        aligned = rem(day - first, step) == 0
        {:ok, :erlang.andalso(aligned,
          :erlang.andalso(Dates.in_range?(first, day, step), Dates.in_range?(day, last, step)))}

      false -> {:ok, false}
    end
  end

  def member?(_range, _date), do: {:ok, false}

  def slice(range) do
    {first, last, step, calendar} = Dates.parameters(range)
    {:ok, Dates.size(first, last, step), fn offset, amount, stride when amount > 0 ->
      start = first + offset * step
      collect(start, step + stride - 1, amount, calendar, [])
    end}
  end

  defp collect(_current, _step, 0, _calendar, reversed), do: :lists.reverse(reversed)

  defp collect(current, step, remaining, calendar, reversed) do
    next = [Dates.date(current, calendar) | reversed]
    collect(current + step, step, remaining - 1, calendar, next)
  end

  def reduce(range, command, reducer) do
    {first, last, step, calendar} = Dates.parameters(range)
    visit(first, last, step, calendar, command, reducer)
  end

  defp visit(_current, _last, _step, _calendar, {:halt, acc}, _reducer), do: {:halted, acc}

  defp visit(current, last, step, calendar, {:suspend, acc}, reducer) do
    {:suspended, acc, fn command -> visit(current, last, step, calendar, command, reducer) end}
  end

  defp visit(current, last, step, calendar, {:cont, acc}, reducer) do
    case Dates.in_range?(current, last, step) do
      false -> {:done, acc}
      true ->
        next = reducer.(Dates.date(current, calendar), acc)
        visit(current + step, last, step, calendar, next, reducer)
    end
  end
end

defmodule ExNative.Std.Inspect.Date.Range do
  @moduledoc false

  def inspect(range, _options), do: ExNative.Native.CalendarDateRange.render(range)
end
