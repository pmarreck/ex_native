defmodule SchedulerDeadlock.A do
  # Each struct needs the other's to compile.
  defstruct b: %SchedulerDeadlock.B{}
end
