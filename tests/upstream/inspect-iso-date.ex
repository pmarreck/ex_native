defmodule NativeDateCustomCalendar do
  def date_to_string(year, month, day), do: "#{year}/#{month}/#{day}"
end

defmodule NativeInspectIsoDate do
  def main do
    [year_text, month_text, day_text] = System.argv()
    year = String.to_integer(year_text)
    month = String.to_integer(month_text)
    day = String.to_integer(day_text)
    date = iso_date(year, month, day)

    IO.puts(inspect(~D[2024-02-29]))
    IO.puts(inspect(~D[0000-01-01]))
    IO.puts(inspect(~D[-0001-12-31]))
    IO.puts(inspect(date, pretty: true, width: 1, printable_limit: 1))
    IO.puts(inspect({date, ~D[1970-01-01], :done}, pretty: true, width: 22))
    IO.puts(inspect([date, ~D[2000-12-31]], pretty: true, width: 22))
    IO.puts(inspect(%{date: date}))
    IO.puts(inspect({date, :done}, limit: 1))
    IO.puts(inspect({date, 26}, base: :hex, syntax_colors: [number: :red, tuple: :yellow]))

    result = IO.inspect(mark(date), width: 3)
    IO.puts(result.calendar == Calendar.ISO and result.year == year)
  end

  def custom do
    IO.puts(inspect(%Date{year: 2024, month: 2, day: 29, calendar: NativeDateCustomCalendar}))
  end

  def small do
    IO.puts(inspect(~D[-0001-12-31]))
    IO.puts(inspect({~D[2024-02-29], %Date{year: 10_000, month: 1, day: 2}},
      pretty: true, width: 14))
  end

  def possible_custom do
    [mode] = System.argv()

    date =
      if mode == "iso",
        do: ~D[2024-02-29],
        else: %Date{year: 2024, month: 2, day: 29, calendar: NativeDateCustomCalendar}

    IO.puts(inspect({:date, date}))
  end

  def malformed do
    IO.puts(inspect(%Date{year: 2024, month: "February", day: 29}))
  end

  defp iso_date(year, month, day), do: %Date{year: year, month: month, day: day}

  defp mark(date) do
    IO.puts("date evaluated")
    date
  end
end
