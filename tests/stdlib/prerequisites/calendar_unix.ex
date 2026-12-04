defmodule NativeCalendarUnixContract do
  def main do
    for {value, units} <- [
          {-377_705_116_800_000_001, [:microsecond]},
          {-377_705_116_800_000_000, [:microsecond]},
          {-377_705_116_799_999_999, [:microsecond]},
          {253_402_300_799_999_999, [:microsecond]},
          {253_402_300_800_000_000, [:microsecond]},
          {-62_167_219_201, [:second]},
          {-62_167_219_200, [:second]},
          {-62_167_219_199, [:second]},
          {-1, [:native, :nanosecond, :microsecond, :millisecond, :second]},
          {0, [:native, :nanosecond, :microsecond, :millisecond, :second]},
          {1, [:native, :nanosecond, :microsecond, :millisecond, :second]}
        ],
        unit <- units do
      IO.inspect({value, unit, Calendar.ISO.from_unix(value, unit)})
    end

    for value <- [-1_000_000_001, -1_000_000, -1, 0, 1, 1_000_000, 1_000_000_001],
        frequency <- [1, 2, 10, 37, 100, 1_000, 10_000, 100_000, 1_000_000, 5_000_000_001] do
      IO.inspect({value, frequency, Calendar.ISO.from_unix(value, frequency)})
    end

    for step <- Range.new(-1_000, 1_000) do
      IO.inspect(Calendar.ISO.from_unix(step * 251_937_925_391_437, :microsecond))
    end

    IO.inspect(valid_date_time?(:erlang.universaltime()))
    IO.inspect(valid_date_time?(:calendar.universal_time()))
    :ok
  end

  defp valid_date_time?({{year, month, day}, {hour, minute, second}}) do
    checked = {year >= 1970, month >= 1, month <= 12, day >= 1, day <= 31,
               hour >= 0, hour <= 23, minute >= 0, minute <= 59,
               second >= 0, second <= 59}
    checked == {true, true, true, true, true, true, true, true, true, true, true}
  end
end
