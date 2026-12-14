# Rejected: a function head with no clause after it, in a module whose
# public function calls a function nothing defines and whose private one
# nothing calls: the module fails for the head before its type check,
# which would find the call and warn of the function.
defmodule ExpanderRejectTainted do
  def run(x), do: missing(x)
  defp head(x)
  defp unused(x), do: x
end
