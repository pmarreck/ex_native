defmodule SchedulerRaise.A do
  # A module body that raises while compiling.
  raise ArgumentError, "raised while compiling"
end
