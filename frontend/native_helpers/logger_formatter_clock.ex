defmodule ExNative.Std.Logger.Formatter do
  @moduledoc false

  def format_date({year, month, day}) do
    [Integer.to_string(year), ?-, decimal(month, 2), ?-, decimal(day, 2)]
  end

  def format_time({hour, minute, second, millisecond}) do
    [decimal(hour, 2), ?:, decimal(minute, 2), ?:, decimal(second, 2),
     ?., decimal(millisecond, 3)]
  end

  defp decimal(value, width) do
    digits = Integer.to_string(value)
    case {width, value < 10, value < 100} do
      {3, true, _} -> [?0, ?0, digits]
      {3, false, true} -> [?0, digits]
      {2, true, _} -> [?0, digits]
      _ -> digits
    end
  end
end
