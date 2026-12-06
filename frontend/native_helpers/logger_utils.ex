defmodule ExNative.Std.Logger.Utils do
  @moduledoc false

  def process_level(%{level: level}, _argument) do
    case Logger.get_process_level(self()) do
      nil ->
        :ignore

      threshold ->
        case :logger.compare_levels(level, threshold) do
          :lt -> :stop
          _ -> :ignore
        end
    end
  end
end
