defmodule SchedulerDependencies.User do
  # A struct and a macro defined in files compiled after this one, so the
  # worker waits on both modules.
  require SchedulerDependencies.Macros
  @default %SchedulerDependencies.Point{x: 1}

  def default, do: @default
  def doubled, do: SchedulerDependencies.Macros.double(21)

  # An unused variable, warned while compiling, and a single-quoted
  # charlist, warned while parsing.
  def unused(value) do
    ignored = value
    'charlist'
  end
end
