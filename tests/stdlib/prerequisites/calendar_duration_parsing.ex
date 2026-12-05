defmodule NativeCalendarDurationParsingContract do
  def main do
    for text <- [
          "P1Y2M3W4DT5H6M7.650S", "-P1Y-2M3W-4DT5H-6M7.650S",
          "+P2D", "-PT-0.6S", "PT-0,00000123S", "PT+0.123456789S",
          "P+0Y0M0W0DT0H0M0S", "PT0.0S", "P-0D", "P9D", "PT-10S",
          "P", "+P", "p1D", "P1d", "P-1.5D", "PT", "P1DT",
          "P1D2M", "P1Y2Y", "P1YT1H2H", "PT1.S", "PT1,S", "PT.1S",
          "PT1.2H", "PT1.2S2S", "PT1S2.0S", "PT1M2H", "P1DT2S ",
          <<?P, 255, ?D>>, <<?P, ?1, ?D, 0>>
        ] do
      IO.inspect(Calendar.ISO.parse_duration(text))
      IO.inspect(duration_result(Duration.from_iso8601(text)))
    end

    digits = :binary.copy("9", 189)
    for text <- [<<"P", digits::binary, "D">>, <<"+P", digits::binary, "D">>,
                 <<"-P", digits::binary, "D">>, <<"P", digits::binary, "9D">>,
                 <<"P", digits::binary, "99D">>] do
      IO.inspect({byte_size(text), duration_result(Duration.from_iso8601(text))})
    end

    IO.inspect(Calendar.ISO.parse_duration(15))
    IO.inspect(fields(Duration.from_iso8601!("PT4,0650S")))
    failed_bang("P1.5DT2S")
    IO.puts("completed")
  end

  defp duration_result({:ok, %Duration{} = duration}), do: {:ok, fields(duration)}
  defp duration_result({:error, reason}) when is_atom(reason), do: {:error, reason}

  defp fields(%Duration{year: year, month: month, week: week, day: day, hour: hour,
                       minute: minute, second: second, microsecond: fraction}) do
    {year, month, week, day, hour, minute, second, fraction}
  end

  defp failed_bang(text) do
    Duration.from_iso8601!(text)
  rescue
    error in ArgumentError -> IO.puts(error.message)
  end
end
