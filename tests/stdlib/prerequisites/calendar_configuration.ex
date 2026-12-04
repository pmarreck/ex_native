defmodule NativeCalendarConfigurationContract do
  def main do
    original = Calendar.get_time_zone_database()
    IO.inspect({:initial, original})
    IO.inspect({:raw_initial, :application.get_env(:elixir, :time_zone_database)})
    IO.inspect({:set, Calendar.put_time_zone_database(NativeCustomDatabase)})
    IO.inspect({:updated, Calendar.get_time_zone_database()})
    IO.inspect({:raw_updated, :application.get_env(:elixir, :time_zone_database)})
    IO.inspect({:delete, Application.delete_env(:elixir, :time_zone_database)})
    IO.inspect({:missing, read_missing()})
    IO.inspect({:raw_missing, :application.get_env(:elixir, :time_zone_database)})
    IO.inspect({:reset, Calendar.put_time_zone_database(original)})
    IO.inspect({:restored, Calendar.get_time_zone_database()})
    IO.puts("completed")
  end

  defp read_missing do
    Calendar.get_time_zone_database()
  rescue
    error in ArgumentError -> error.message
  end
end
