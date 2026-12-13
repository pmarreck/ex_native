# A script whose top level aliases a module: the alias reaches the module
# after it and the statements the frontend wraps, which repeat it.
alias ExpanderScriptDirectiveTarget, as: Target

defmodule ExpanderScriptDirectiveTarget do
  def value, do: Target
end

Target.value()
