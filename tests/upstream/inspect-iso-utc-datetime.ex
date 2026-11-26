defmodule NativeUtcCustomCalendar do
  def datetime_to_string(_, _, _, _, _, _, _, _, _, _, _), do: "custom clock"
end

defmodule NativeInspectIsoUtcDateTime do
  def main do
    [year, month, day, abbr] = System.argv()

    value =
      utc_value(String.to_integer(year), String.to_integer(month), String.to_integer(day), abbr)

    IO.puts(inspect(value))
    IO.puts(inspect({value, 31}, pretty: true, width: 23))
    IO.puts(inspect([value, ~U[0000-01-01 00:00:00Z]], pretty: true, width: 1))
    IO.puts(inspect(%{datetime: value}, pretty: true, width: 23))
    IO.puts(inspect({value, 31}, limit: 1, printable_limit: 0))
    IO.puts(inspect({value, 31}, base: :hex, syntax_colors: [number: "<n>", reset: "</n>"]))
    result = IO.inspect(mark(value), pretty: true, width: 1)
    IO.puts(result.calendar == Calendar.ISO and result.microsecond == {123_999, 2})
    IO.puts(result.zone_abbr == abbr)
  end

  def small do
    IO.puts(inspect(~U[2024-02-29 23:59:59Z]))
    IO.puts(inspect(~U[-0001-01-02 03:04:05.000600Z]))
    IO.puts(inspect(~U[2024-02-29 01:02:03.0Z]))
    IO.puts(inspect(~U[2024-02-29 01:02:03.04Z]))
    IO.puts(inspect(~U[2024-02-29 01:02:03.045Z]))
    IO.puts(inspect(~U[2024-02-29 01:02:03.0456Z]))
    IO.puts(inspect(~U[2024-02-29 01:02:03.04560Z]))
    IO.puts(inspect(~U[2024-02-29T01:02:03.045600+00:00]))
    IO.puts(inspect(utc_value(10_000, 4, 6, "unspecified")))
  end

  def other_zone, do: IO.puts(inspect(non_utc()))

  def utc_offset do
    IO.puts(
      inspect(%DateTime{
        year: 2024,
        month: 2,
        day: 29,
        hour: 3,
        minute: 4,
        second: 5,
        time_zone: "Etc/UTC",
        zone_abbr: "UTC",
        utc_offset: 3600,
        std_offset: 0
      })
    )
  end

  def std_offset do
    IO.puts(
      inspect(%DateTime{
        year: 2024,
        month: 2,
        day: 29,
        hour: 3,
        minute: 4,
        second: 5,
        time_zone: "Etc/UTC",
        zone_abbr: "UTC",
        utc_offset: 0,
        std_offset: 3600
      })
    )
  end

  def cancelled_offsets do
    IO.puts(
      inspect(%DateTime{
        year: 2024,
        month: 2,
        day: 29,
        hour: 3,
        minute: 4,
        second: 5,
        time_zone: "Etc/UTC",
        zone_abbr: "UTC",
        utc_offset: 3600,
        std_offset: -3600
      })
    )
  end

  def custom_calendar do
    IO.puts(
      inspect(%DateTime{
        year: 2024,
        month: 2,
        day: 29,
        hour: 3,
        minute: 4,
        second: 5,
        time_zone: "Etc/UTC",
        zone_abbr: "UTC",
        utc_offset: 0,
        std_offset: 0,
        calendar: NativeUtcCustomCalendar
      })
    )
  end

  def unproven do
    [zone] = System.argv()

    IO.puts(
      inspect(%DateTime{
        year: 2024,
        month: 2,
        day: 29,
        hour: 3,
        minute: 4,
        second: 5,
        time_zone: zone,
        zone_abbr: "UTC",
        utc_offset: 0,
        std_offset: 0
      })
    )
  end

  def mixed do
    value =
      case System.argv() do
        [] -> utc_value(2024, 2, 29, "UTC")
        _ -> non_utc()
      end

    IO.puts(inspect({:datetime, value}))
  end

  def malformed, do: IO.puts(inspect(utc_value(2024, 2, 29, :utc)))

  defp utc_value(year, month, day, abbr) do
    %DateTime{
      year: year,
      month: month,
      day: day,
      hour: 3,
      minute: 4,
      second: 5,
      microsecond: {123_999, 2},
      time_zone: "Etc/UTC",
      zone_abbr: abbr,
      utc_offset: 0,
      std_offset: 0
    }
  end

  defp non_utc do
    %DateTime{
      year: 2024,
      month: 2,
      day: 29,
      hour: 3,
      minute: 4,
      second: 5,
      time_zone: "UTC",
      zone_abbr: "UTC",
      utc_offset: 0,
      std_offset: 0
    }
  end

  defp mark(value) do
    IO.puts("UTC datetime evaluated")
    value
  end
end
