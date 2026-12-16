# The required module exports both a macro and a function. A call to
# the function stays a function call.
defmodule ExpanderRequireTarget do
  defmacro twice(x), do: quote(do: {unquote(x), unquote(x)})
  def value, do: :target
end

defmodule ExpanderRequireUser do
  require ExpanderRequireTarget
  def value, do: ExpanderRequireTarget.value()
end
