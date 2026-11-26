defmodule NativeNaiveCustomCalendar do
  def naive_datetime_to_string(year, month, day, hour, minute, second, {microsecond, precision}) do
    "#{year}/#{month}/#{day} #{hour}.#{minute}.#{second}.#{microsecond}/#{precision}"
  end
end

defmodule NativeInspectIsoNaiveDateTime do
  def main do
    [year, month, day] = System.argv()
    value = iso_value(String.to_integer(year), String.to_integer(month), String.to_integer(day))

    IO.puts(inspect(value))
    IO.puts(inspect({value, 31}, pretty: true, width: 22))
    IO.puts(inspect([value, ~N[0000-01-01 00:00:00]], pretty: true, width: 1))
    IO.puts(inspect(%{datetime: value}, pretty: true, width: 23))
    IO.puts(inspect({value, 31}, limit: 1, printable_limit: 0))
    IO.puts(inspect({value, 31}, base: :hex, syntax_colors: [number: "<n>", reset: "</n>"]))
    result = IO.inspect(mark(value), pretty: true, width: 1)
    IO.puts(result.calendar == Calendar.ISO and result.microsecond == {123_999, 2})
  end

  def small do
    IO.puts(inspect(~N[2024-02-29T23:59:59]))
    IO.puts(inspect(~N[-0001-01-02 03:04:05.000600]))
    IO.puts(inspect(~N[2024-02-29 01:02:03.0]))
    IO.puts(inspect(~N[2024-02-29 01:02:03.04]))
    IO.puts(inspect(~N[2024-02-29 01:02:03.045]))
    IO.puts(inspect(~N[2024-02-29 01:02:03.0456]))
    IO.puts(inspect(~N[2024-02-29 01:02:03.04560]))
    IO.puts(inspect(~N[2024-02-29 01:02:03.045600]))
    IO.puts(inspect(iso_value(-10_000, 4, 6)))
  end

  def custom, do: IO.puts(inspect(custom_value()))

  def mixed do
    value =
      case System.argv() do
        [] -> iso_value(2024, 2, 29)
        _ -> custom_value()
      end

    IO.puts(inspect({:datetime, value}))
  end

  def unproven do
    [hour] = System.argv()

    IO.puts(
      inspect(%NaiveDateTime{
        year: 2024,
        month: 2,
        day: 29,
        hour: String.to_integer(hour),
        minute: 4,
        second: 5
      })
    )
  end

  def malformed do
    IO.puts(inspect(iso_value(2024, :february, 29)))
  end

  defp iso_value(year, month, day) do
    %NaiveDateTime{
      year: year,
      month: month,
      day: day,
      hour: 3,
      minute: 4,
      second: 5,
      microsecond: {123_999, 2}
    }
  end

  defp custom_value do
    %NaiveDateTime{
      year: 2024,
      month: 2,
      day: 29,
      hour: 3,
      minute: 4,
      second: 5,
      microsecond: {123_999, 2},
      calendar: NativeNaiveCustomCalendar
    }
  end

  defp mark(value) do
    IO.puts("naive datetime evaluated")
    value
  end
end
