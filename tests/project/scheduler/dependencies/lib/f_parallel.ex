defmodule SchedulerDependencies.Parallel do
  # Kernel.ParallelCompiler.pmap/2 while a module body compiles.
  @squares Kernel.ParallelCompiler.pmap([1, 2, 3], fn n -> n * n end)

  def squares, do: @squares
end
