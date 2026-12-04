defmodule EnvHelper do
  def time_zone_periods_from_wall_datetime(_, "Fixture/Zone") do
    {:ok, %{utc_offset: 3_600, std_offset: 0, zone_abbr: "FXT"}}
  end

  def settings, do: {Application.get_env(:env_helper, :mode), Application.fetch_env!(:env_helper, :level)}
end
