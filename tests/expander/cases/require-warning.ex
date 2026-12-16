defmodule ExpanderCase.Unrequired do
  defmacro one(arg), do: quote(do: unquote(arg) + 1)
end

defmodule ExpanderCase.UnrequiredCaller do
  alias ExpanderCase.Unrequired, as: Target
  def call(x), do: Target.one(x)
  def odd(x), do: Integer.is_odd(x)
end

defmodule ExpanderCase.CapturedMacro do
  def odd, do: &Integer.is_odd/1
end

defmodule ExpanderCase.Suppressed do
  @compile {:no_warn_undefined, Integer}
  def odd(x), do: Integer.is_odd(x)
end
