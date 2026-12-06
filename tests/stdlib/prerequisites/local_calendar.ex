defmodule NativeLocalCalendarContract do
  def main do
    for utc <- [
          {{1901, 12, 31}, {23, 59, 59}},
          {{1902, 1, 1}, {0, 0, 0}},
          {{1969, 12, 31}, {23, 59, 59}},
          {{1970, 1, 1}, {0, 0, 0}},
          {{2024, 3, 10}, {6, 59, 59}},
          {{2024, 3, 10}, {7, 0, 0}},
          {{2024, 11, 3}, {5, 59, 59}},
          {{2024, 11, 3}, {6, 0, 0}},
          {{3001, 1, 1}, {0, 0, 0}},
          {{9999, 12, 31}, {23, 59, 59}},
          {{2023, 2, 29}, {1, 30, 0}},
          {{2024, 12, 31}, {23, 59, 60}}
        ],
        do: local(utc)

    for timestamp <- [-1_234_567, -1, 0, 1_710_054_000_123_456] do
      IO.inspect({:utc, timestamp, Logger.Formatter.system_time_to_date_time_ms(timestamp, true)})
      IO.inspect({:local, timestamp, Logger.Formatter.system_time_to_date_time_ms(timestamp, false)})
      IO.inspect({:default, timestamp, Logger.Formatter.system_time_to_date_time_ms(timestamp)})
    end

    IO.inspect({:milliseconds, :calendar.system_time_to_local_time(1_710_054_000_123, :millisecond)})
    IO.puts("completed")
  end

  defp local(utc) do
    result =
      try do
        {:ok, :erlang.universaltime_to_localtime(utc)}
      catch
        :error, reason -> {:error, reason}
      end

    IO.inspect({utc, result})
  end
end
