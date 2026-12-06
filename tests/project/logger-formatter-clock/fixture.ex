defmodule NativeLoggerFormatterClock do
  def main do
    date = Logger.Formatter.format_date({7, 3, 9})
    time = Logger.Formatter.format_time({0, 9, 10, 7})
    IO.inspect(date === ["7", ?-, [?0, "3"], ?-, [?0, "9"]])
    IO.inspect(time === [[?0, "0"], ?:, [?0, "9"], ?:, "10", ?., [?0, ?0, "7"]])
    IO.puts(IO.iodata_to_binary(date))
    IO.puts(IO.iodata_to_binary(time))
    IO.puts(IO.iodata_to_binary(Logger.Formatter.format_date({2024, 12, 31})))
    IO.puts(IO.iodata_to_binary(Logger.Formatter.format_time({23, 59, 59, 10})))
    IO.puts(IO.iodata_to_binary(Logger.Formatter.format_time({23, 59, 59, 100})))
    IO.inspect(:calendar.system_time_to_universal_time(-1, :millisecond))
    IO.inspect(:calendar.system_time_to_universal_time(0, :second))
    IO.inspect(:calendar.system_time_to_universal_time(2, 3))
    IO.inspect(:calendar.system_time_to_universal_time(-1, 3))
    IO.inspect(:calendar.system_time_to_universal_time(-62_167_219_200, :second))
    IO.inspect(:calendar.system_time_to_universal_time(951_782_400_001, :millisecond))
    IO.inspect(:calendar.system_time_to_universal_time(253_402_300_800, :second))
    IO.inspect(:calendar.system_time_to_universal_time(10_000_000_000_000_000_000_000_000, :second))
    try do
      :calendar.system_time_to_universal_time(-62_167_219_201, :second)
    catch
      :error, :function_clause -> IO.puts("pre-Gregorian date rejected")
    end
    IO.puts("completed")
  end
end
