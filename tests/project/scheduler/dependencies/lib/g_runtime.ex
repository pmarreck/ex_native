defmodule SchedulerDependencies.Runtime do
  # A call to a module nothing defines, which the group pass check warns on.
  def call, do: SchedulerDependencies.Nowhere.call()
end
