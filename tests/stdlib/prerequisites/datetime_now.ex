defmodule NativeDateTimeNowDatabase do
  def time_zone_period_from_utc_iso_days({_day, {parts, 86_400_000_000}}, "Test/Clock")
      when {parts >= 0, parts < 86_400_000_000} == {true, true} do
    IO.puts("database queried in UTC")
    {:ok, %{utc_offset: -18_005, std_offset: 3_600, zone_abbr: "TEST"}}
  end

  def time_zone_period_from_utc_iso_days(_days, _zone), do: {:error, :time_zone_not_found}
end

defmodule NativeDateTimeNowContract do
  def main do
    db = NativeDateTimeNowDatabase
    missing = "Missing/\"zone"
    clock = "Test/Clock"

    check_read(fn -> DateTime.now("Etc/UTC") end)
    check_read(fn -> DateTime.now("Etc/UTC", NativeUnreachableNowDatabase) end)
    check_read(fn -> {:ok, DateTime.now!("Etc/UTC")} end)
    check_read(fn -> DateTime.now(clock, db) end)
    check_read(fn -> {:ok, DateTime.now!(clock, db)} end)

    observe_error(DateTime.now(clock))
    observe_error(DateTime.now(missing, db))

    try do
      DateTime.now!(clock)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    try do
      DateTime.now!(missing, db)
    rescue
      caught in ArgumentError -> IO.puts(caught.message)
    end

    prior = Calendar.get_time_zone_database()
    Calendar.put_time_zone_database(db)
    check_read(fn -> DateTime.now(clock) end)
    check_read(fn -> {:ok, DateTime.now!(clock)} end)
    Calendar.put_time_zone_database(prior)

    IO.puts("completed")
  end

  defp check_read(read) do
    before = System.os_time(:microsecond)
    {:ok, datetime} = read.()
    after_read = System.os_time(:microsecond)
    reading = DateTime.to_unix(datetime, :microsecond)
    {_microseconds, precision} = datetime.microsecond
    bracketed = {before <= reading, reading <= after_read} == {true, true}
    IO.inspect({datetime.calendar, datetime.time_zone, datetime.zone_abbr,
      datetime.utc_offset, datetime.std_offset, precision, bracketed})
    :ok
  end

  defp observe_error({:error, :utc_only_time_zone_database}), do: IO.puts("UTC-only database")
  defp observe_error({:error, :time_zone_not_found}), do: IO.puts("zone not found")
end
