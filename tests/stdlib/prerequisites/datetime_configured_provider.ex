defmodule NativeOffsetDatabase do
  def time_zone_periods_from_wall_datetime(_, "Fixture/Zone") do
    {:ok, %{utc_offset: 3_600, std_offset: 1_800, zone_abbr: "FDT"}}
  end
end

defmodule NativeMissingPeriodDatabase do
  def time_zone_periods_from_wall_datetime(_, _), do: {:error, :time_zone_not_found}
end

defmodule NativeConfiguredDateTimeContract do
  def main do
    wall = %NaiveDateTime{
      calendar: Calendar.ISO, year: 2024, month: 2, day: 29, hour: 12,
      minute: 0, second: 0, microsecond: {123_456, 6}
    }

    initial = Calendar.get_time_zone_database()
    IO.inspect({:initial_utc, offset(DateTime.from_naive(wall, "Etc/UTC"))})
    IO.inspect({:initial_other, offset(DateTime.from_naive(wall, "Fixture/Zone"))})

    for database <- [NativeOffsetDatabase, NativeMissingPeriodDatabase, NativeOffsetDatabase] do
      :ok = Calendar.put_time_zone_database(database)
      IO.inspect({database, offset(DateTime.from_naive(wall, "Fixture/Zone"))})
    end

    IO.inspect({:explicit, offset(DateTime.from_naive(wall, "Fixture/Zone", NativeMissingPeriodDatabase))})
    :ok = :application.set_env(:elixir, :time_zone_database, NativeUnavailableTimeZoneDatabase)
    IO.inspect({:undefined_provider, exception_kind(wall, "Fixture/Zone")})
    IO.inspect({:configured_utc, offset(DateTime.from_naive(wall, "Etc/UTC"))})
    :ok = :application.unset_env(:elixir, :time_zone_database)
    IO.inspect({:missing_setting, exception_kind(wall, "Etc/UTC")})
    :ok = Calendar.put_time_zone_database(initial)
    IO.inspect({:restored, offset(DateTime.from_naive(wall, "Fixture/Zone"))})
    IO.puts("completed")
  end

  defp offset({:ok, datetime}) do
    {:ok, datetime.microsecond, datetime.utc_offset, datetime.std_offset, datetime.zone_abbr}
  end

  defp offset({:error, reason}) when is_atom(reason), do: {:error, reason}

  defp exception_kind(wall, zone) do
    _ = DateTime.from_naive(wall, zone)
    :unexpected
  rescue
    _error in UndefinedFunctionError -> :undefined_function
    _error in ArgumentError -> :argument_error
  end
end
