defmodule NativeOperatingSystemClockContract do
  def main do
    IO.inspect(epoch_seconds?(:erlang.convert_time_unit(:os.system_time(), :native, :second)))
    IO.inspect(epoch_seconds?(:erlang.convert_time_unit(System.os_time(), :native, :second)))

    for unit <- [:second, :seconds, :millisecond, :milli_seconds, :microsecond, :micro_seconds,
                 :nanosecond, :nano_seconds, :native, :perf_counter] do
      IO.inspect(epoch_seconds?(:erlang.convert_time_unit(:os.system_time(unit), unit, :second)))
    end

    for rate <- [1, 7, 1_000_000_000_000, 1_267_650_600_228_229_401_496_703_205_376] do
      IO.inspect(epoch_seconds?(div(:os.system_time(rate), rate)))
      IO.inspect(epoch_seconds?(div(:erlang.system_time(rate), rate)))
      IO.inspect(:erlang.convert_time_unit(3, :second, rate) === 3 * rate)
      IO.inspect(:erlang.convert_time_unit(-1, rate, :second) === -1)
      IO.inspect(:erlang.convert_time_unit(rate - 1, rate, :second) === 0)
    end

    IO.inspect(:erlang.convert_time_unit(-1, 1_267_650_600_228_229_401_496_703_205_376, :second))
    IO.inspect(invalid_unit(:unrecognized))
    IO.inspect(invalid_unit(0))
    IO.inspect(invalid_unit(-1_267_650_600_228_229_401_496_703_205_376))
  end

  # Wall clocks may step in either direction. Unit tests can compare the
  # normalized epoch reading to calendar bounds without depending on order.
  defp epoch_seconds?(value) when value < 1_700_000_000, do: false
  defp epoch_seconds?(value) when value < 4_102_444_800, do: true
  defp epoch_seconds?(_), do: false

  defp invalid_unit(unit) do
    :os.system_time(unit)
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
