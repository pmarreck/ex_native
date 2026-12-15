defmodule SchedulerDependencies.Parallel do
  # Kernel.ParallelCompiler.pmap/2 while a module body compiles. It shares
  # a file with SchedulerDependencies.Soft, before it, so the two never run
  # at once: a pmap whose tasks have exited counts as waiting until it
  # reports them, and the compiler answers a wait on a module no file
  # defines with :not_found ({:error, :nofile}) when that wait is the only
  # one, but with :deadlock ({:error, :unavailable}) when it finds the
  # pmap waiting too, so in a file of its own Soft's answer followed timing.
  @squares Kernel.ParallelCompiler.pmap([1, 2, 3], fn n -> n * n end)

  def squares, do: @squares
end

defmodule SchedulerDependencies.Soft do
  # Code.ensure_compiled/1 of a module no file defines, which the scheduler
  # answers last, and of one a later file defines.
  @missing Code.ensure_compiled(SchedulerDependencies.Missing)
  @later Code.ensure_compiled(SchedulerDependencies.Later)

  def results, do: {@missing, @later}
end
