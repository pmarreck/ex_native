defmodule NativeTimeCustomCalendar do
  def time_to_string(hour, minute, second, {microsecond, precision}) do
    "#{hour}.#{minute}.#{second}.#{microsecond}/#{precision}"
  end
end

defmodule NativeInspectIsoTime do
  def main do
    midnight = ~T[00:00:00]
    time = sample()

    IO.puts(inspect(midnight))
    IO.puts(inspect(~T[01:02:03.0]))
    IO.puts(inspect(~T[01:02:03.04]))
    IO.puts(inspect(~T[01:02:03.045]))
    IO.puts(inspect(~T[01:02:03.0456]))
    IO.puts(inspect(~T[01:02:03.04560]))
    IO.puts(inspect(time))
    IO.puts(inspect(~T[23:59:59.999999]))
    IO.puts(inspect(%Time{hour: 4, minute: 5, second: 6, microsecond: {123_999, 2}}))
    IO.puts(inspect(%Time{hour: 4, minute: 5, second: 6, microsecond: {123_999, 0}}))
    IO.puts(inspect(%Time{hour: 4, minute: 5, second: 6}))

    selected =
      case System.argv() do
        [] -> midnight
        _ -> time
      end

    IO.puts(inspect({selected, time, 31}, pretty: true, width: 24))
    IO.puts(inspect([time, midnight], pretty: true, width: 1))
    IO.puts(inspect(%{time: time}, pretty: true, width: 15))
    IO.puts(inspect({time, 31}, limit: 1, printable_limit: 0))
    IO.puts(inspect({time, 31}, base: :hex, syntax_colors: [number: "<n>", reset: "</n>"]))

    result = IO.inspect(mark(time), pretty: true, width: 1)
    IO.puts(result.calendar == Calendar.ISO and result.microsecond == {45_600, 6})
  end

  def big do
    IO.puts(String.to_integer("123456789012345678901"))
    main()
  end

  def custom, do: IO.puts(inspect(custom_time()))

  def mixed do
    value =
      case System.argv() do
        [] -> sample()
        _ -> custom_time()
      end

    IO.puts(inspect({:time, value}))
  end

  def invalid_hour, do: IO.puts(inspect(%Time{hour: 24, minute: 5, second: 6}))

  def invalid_precision do
    IO.puts(inspect(%Time{hour: 4, minute: 5, second: 6, microsecond: {82, 7}}))
  end

  def malformed do
    IO.puts(inspect(%Time{hour: 4, minute: 5, second: 6, microsecond: {82, :all}}))
  end

  def unproven do
    [hour] = System.argv()
    IO.puts(inspect(%Time{hour: String.to_integer(hour), minute: 5, second: 6}))
  end

  defp sample, do: ~T[01:02:03.045600]

  defp custom_time do
    %Time{
      hour: 4,
      minute: 5,
      second: 6,
      microsecond: {82, 3},
      calendar: NativeTimeCustomCalendar
    }
  end

  defp mark(value) do
    IO.puts("time evaluated")
    value
  end
end
