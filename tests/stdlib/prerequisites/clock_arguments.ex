defmodule NativeClockArgumentContract do
  def main do
    for time <- [-4, 0, 3, 1.5, :not_an_integer],
        from <- [:second, -5, "invalid unit", 37],
        to <- [:microsecond, :invalid_destination] do
      IO.inspect({time, from, to})
      convert(time, from, to)
    end

    convert(mark("value", :bad_time), mark("from", "bad frequency"), mark("to", 0))
    convert_system(mark("System value", :bad_time), :seconds, :microsecond)
    convert_system(:bad_time, :bad_system_unit, :milliseconds)
    read_offset("bad frequency")
    read_offset(0)
    IO.puts("completed")
  end

  defp mark(label, value) do
    IO.puts(label)
    value
  end

  defp convert(value, from, to) do
    IO.inspect({:ok, :erlang.convert_time_unit(value, from, to)})
  rescue
    error in ArgumentError -> IO.inspect({:error, Exception.message(error)})
  end

  defp convert_system(value, from, to) do
    IO.inspect({:ok, System.convert_time_unit(value, from, to)})
  rescue
    error in ArgumentError -> IO.inspect({:error, Exception.message(error)})
  end

  defp read_offset(unit) do
    :erlang.time_offset(unit)
    IO.puts("unexpected offset success")
  rescue
    error in ArgumentError -> IO.inspect({:error, Exception.message(error)})
  end
end
