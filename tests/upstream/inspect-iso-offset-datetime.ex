defmodule NativeInspectIsoOffsetDateTime do
  defmacrop value(year, zone, abbreviation, utc, standard) do
    quote do
      %DateTime{
        year: unquote(year),
        month: 2,
        day: 29,
        hour: 3,
        minute: 4,
        second: 5,
        microsecond: {123_999, 2},
        time_zone: unquote(zone),
        zone_abbr: unquote(abbreviation),
        utc_offset: unquote(utc),
        std_offset: unquote(standard)
      }
    end
  end

  def main do
    [mode, year, abbreviation] = System.argv()
    year = String.to_integer(year)

    datetime =
      case mode do
        "west" -> value(year, "America/New_York", abbreviation, -18_000, 3600)
        "east" -> value(year, "Asia/Kathmandu", abbreviation, 20_700, 0)
        "zero" -> value(year, "Europe/Lisbon", abbreviation, -3600, 3600)
        "alias" -> value(year, "UTC", abbreviation, 0, 0)
        _ -> value(year, "Etc/UTC", abbreviation, 0, 0)
      end

    IO.puts(inspect(datetime))
    IO.puts(inspect({datetime, 31}, pretty: true, width: 23))
    IO.puts(inspect([datetime, ~U[0000-01-01 00:00:00Z]], pretty: true, width: 1))
    IO.puts(inspect(%{datetime: datetime}, pretty: true, width: 23))
    IO.puts(inspect({datetime, 31}, limit: 1, printable_limit: 0))
    IO.puts(inspect({datetime, 31}, base: :hex, syntax_colors: [number: "<n>", reset: "</>"]))
    result = IO.inspect(mark(datetime), pretty: true, width: 1)
    IO.puts(result.calendar == Calendar.ISO and result.microsecond == {123_999, 2})
    IO.puts(result.zone_abbr == abbreviation)
  end

  def small do
    IO.puts(inspect(value(10_000, "Unusual/Offset", "", 4_294_967_280, 60)))
    IO.puts(inspect(value(-1, "Unusual/Offset", "max", 9_223_372_036_854_775_800, 0)))
    IO.puts(inspect(value(-1, "Unusual/Offset", "min", -9_223_372_036_854_775_800, 0)))
    IO.puts(inspect(value(-1, "America/St_Johns", "NST", -12_600, 0)))
  end

  def unaligned, do: IO.puts(inspect(value(2024, "UTC", "UTC", 1, -1)))

  def overflow do
    IO.puts(inspect(value(2024, "UTC", "UTC", 9_223_372_036_854_775_800, 60)))
  end

  def dynamic do
    offset =
      case System.argv() do
        [] -> 3600
        _ -> 7200
      end

    IO.puts(inspect(value(2024, "Europe/Paris", "CET", offset, 0)))
  end

  def mixed_unproven do
    datetime =
      case System.argv() do
        [] -> value(2024, "Europe/Paris", "CET", 3600, 0)
        _ -> value(2024, "Europe/Paris", "CET", 3601, 0)
      end

    IO.puts(inspect({:datetime, datetime}))
  end

  def malformed, do: IO.puts(inspect(value(2024, "Europe/Paris", :cet, 3600, 0)))

  defp mark(value) do
    IO.puts("offset datetime evaluated")
    value
  end
end
