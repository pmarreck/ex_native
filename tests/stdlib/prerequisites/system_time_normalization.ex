defmodule NativeSystemTimeNormalizationContract do
  def main do
    for unit <- [:seconds, :milliseconds, :microseconds, :nanoseconds,
                 :milli_seconds, :micro_seconds, :nano_seconds] do
      IO.inspect({unit, System.convert_time_unit(-1, unit, :microsecond),
        System.convert_time_unit(7, :second, unit)})
      IO.inspect(Calendar.ISO.from_unix(-1, unit))
    end

    for value <- [-1_000_000_000_000_000_000_007, -1001, -1, 0, 17, 1_000_000_000_000_000_000_007],
        from <- [1, 37, 10_000_000_000_000_000_000_007],
        to <- [1, 11, 10_000_000_000_000_000_000_019] do
      IO.inspect(System.convert_time_unit(value, from, to))
      IO.inspect(:erlang.convert_time_unit(value, from, to))
    end

    IO.inspect({System.convert_time_unit(1, :second, :native),
      System.convert_time_unit(-1, :native, :second)})
    IO.inspect({is_integer(System.system_time(:milli_seconds)),
      is_integer(System.os_time(:microseconds)), is_integer(System.monotonic_time(:nanoseconds))})
    IO.inspect(System.monotonic_time(:second) <= System.monotonic_time(:seconds))
    IO.inspect(first_caller())
    IO.inspect(second_caller())
    IO.inspect(first_caller())
    IO.inspect(second_caller())

    IO.inspect(conversion_error(:perf_counter, :unknown_time_unit))
    IO.inspect(conversion_error(:second, :unknown_time_unit))
    IO.inspect(conversion_error(:second, 0))
    IO.inspect(conversion_error(-3, :second))
    IO.inspect(calendar_error("invalid type"))
    IO.inspect(clock_errors())
    IO.puts("completed")
  end

  def actors do
    owner = self()
    for worker <- [1, 2, 3, 4] do
      spawn(fn -> convert_actor(owner, worker) end)
    end

    for worker <- [1, 2, 3, 4] do
      receive do
        {:converted, ^worker, value} -> IO.inspect({worker, value})
      end
    end

    IO.puts("completed")
  end

  defp convert_actor(owner, worker) do
    converted = System.convert_time_unit(worker, :seconds, :millisecond)
    send(owner, {:converted, worker, converted})
  end

  defp first_caller, do: {:first, tail_warning()}
  defp second_caller, do: {:second, tail_warning()}
  defp tail_warning, do: System.convert_time_unit(1, :seconds, :millisecond)

  defp conversion_error(from, to) do
    System.convert_time_unit(0, from, to)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp calendar_error(unit) do
    Calendar.ISO.from_unix(0, unit)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp clock_errors do
    {system_error(:perf_counter), os_error("invalid type"), monotonic_error(0)}
  end

  defp system_error(unit) do
    System.system_time(unit)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp os_error(unit) do
    System.os_time(unit)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp monotonic_error(unit) do
    System.monotonic_time(unit)
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
