defmodule NativeCalendarDurationInputsContract do
  def main do
    fields(Duration.new!([]))
    fields(Duration.new!([day: 2, month: -3, day: 5]))
    fields(Duration.new!(%{second: 6, microsecond: {-71, 6}}))
    fields(Duration.new!(%Duration{hour: -1, microsecond: {2, 9}}))

    pairs = Stream.map([week: 2, month: 4], &observe/1)
    fields(Duration.new!(pairs))

    report(fn -> Duration.new!([month: nil]) end)
    report(fn -> Duration.new!([years: 1]) end)
    report(fn -> Duration.new!([microsecond: {1, 2, 3}]) end)
    report(fn -> Duration.new!([microsecond: {100, 7}]) end)
    report(fn -> Duration.new!([microsecond: {100, 1.0}]) end)
    IO.puts("completed")
  end

  defp observe({unit, _value} = pair) do
    IO.puts(Atom.to_string(unit))
    pair
  end

  defp fields(%Duration{} = duration) do
    IO.puts(inspect({duration.year, duration.month, duration.week, duration.day,
      duration.hour, duration.minute, duration.second, duration.microsecond}))
  end

  defp report(operation) do
    operation.()
    IO.puts("unexpected success")
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
