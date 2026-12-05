defmodule NativeCalendarISOIodataContract do
  def main do
    dates()
    clocks()
    datetimes()
    invalid_fields()
    IO.puts("completed")
  end

  defp dates do
    observe(Calendar.ISO.date_to_iodata(-99, 1, 31))

    for {year, month, day} <- [
          {-9, 1, 31}, {0, 1, 1}, {2024, 2, 29}, {10_001, -2, 0},
          {9_223_372_036_854_775_808, 12, 33}, {-9_223_372_036_854_775_809, -10, -100}
        ] do
      for format <- [:basic, :extended] do
        observe(Calendar.ISO.date_to_iodata(year, month, day, format))
      end
    end
  end

  defp clocks do
    observe(Calendar.ISO.time_to_iodata(0, 0, 0, {0, 0}))

    for {hour, minute, second, value} <- [{2, 3, 4, 1}, {12, 34, 56, 129_876}, {23, 59, 59, 999_999}] do
      for precision <- [0, 1, 2, 3, 4, 5, 6] do
        for format <- [:basic, :extended] do
          observe(Calendar.ISO.time_to_iodata(hour, minute, second, {value, precision}, format))
        end
      end
    end
  end

  defp datetimes do
    observe(Calendar.ISO.naive_datetime_to_iodata(2000, 2, 29, 2, 3, 4, {555, 3}))
    observe(Calendar.ISO.datetime_to_iodata(2000, 2, 29, 2, 3, 4, {555, 3}, "Etc/UTC", "UTC", 0, 0))

    for format <- [:basic, :extended] do
      observe(Calendar.ISO.naive_datetime_to_iodata(-2000, 2, 29, 12, 3, 40, {1, 6}, format))

      for {zone, abbr, utc, std} <- [
            {"Etc/UTC", "UTC", 0, 0}, {"Etc/UTC", "UTC", 1, -1},
            {"Example/None", "ZERO", 0, 0}, {"Example/West", "W", -1, 0},
            {"Example/East", "E", 3_630, 60}, {"Example/Wide", "", -360_001, 1}
          ] do
        observe(Calendar.ISO.datetime_to_iodata(2000, 2, 29, 2, 3, 4, {555, 3}, zone, abbr, utc, std, format))
      end
    end
  end

  defp invalid_fields do
    for {hour, minute, second, fraction} <- [
          {23, 59, 59, {99, 5}}, {24, 0, 0, {0, 0}}, {23, 60, 0, {0, 0}},
          {23, 59, 60, {0, 0}}, {0, 0, 0, {1_000_000, 6}}, {0, 0, 0, {0, 7}},
          {0, 0, 0, {-1, 1}}
        ] do
      try do
        observe(Calendar.ISO.time_to_iodata(hour, minute, second, fraction))
      rescue
        FunctionClauseError -> IO.puts("invalid time fields")
      end
    end

    for format <- [:basic, :unknown] do
      try do
        observe(Calendar.ISO.date_to_iodata(2000, 2, 29, format))
      rescue
        FunctionClauseError -> IO.puts("invalid date format")
      end

      try do
        observe(Calendar.ISO.time_to_iodata(2, 3, 4, {555, 3}, format))
      rescue
        FunctionClauseError -> IO.puts("invalid time format")
      end
    end
  end

  defp observe(iodata) do
    IO.puts(inspect(iodata, charlists: :as_lists, width: :infinity, limit: :infinity))
    IO.puts(IO.iodata_to_binary(iodata))
    IO.inspect(:erlang.iolist_size(iodata))
  end
end
