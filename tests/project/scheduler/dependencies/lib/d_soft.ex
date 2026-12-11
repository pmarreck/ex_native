defmodule SchedulerDependencies.Soft do
  # Code.ensure_compiled/1 of a module no file defines, which the scheduler
  # answers last, and of one a later file defines.
  @missing Code.ensure_compiled(SchedulerDependencies.Missing)
  @later Code.ensure_compiled(SchedulerDependencies.Later)

  def results, do: {@missing, @later}
end
