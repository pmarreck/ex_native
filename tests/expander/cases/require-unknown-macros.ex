# A call to a required module whose macros the expander cannot know (it
# defines one, which the expander does not expand yet) may be a macro's,
# so the module making it is not expanded; once the expander knows
# them, the call is a function's.
defmodule ExpanderRequireTarget do
  defmacro twice(x), do: quote(do: {unquote(x), unquote(x)})
  def value, do: :target
end

defmodule ExpanderRequireUser do
  require ExpanderRequireTarget
  def value, do: ExpanderRequireTarget.value()
end
