# An alias used by a compile option, multiple specifications for a
# function and a private helper whose specification must be retained.
defmodule ExpanderCase.Specs do
  alias External.Helper, as: Remote
  @compile {:no_warn_undefined, Remote}

  @spec identity(binary()) :: binary()
  @spec identity(atom()) :: atom()
  def identity(x), do: x

  @spec mappings(%{required(Remote.t()) => {integer(), atom()}}) :: map()
  def mappings(values), do: values

  @spec values(value :: binary() | atom() | integer()) :: list(atom())
  def values(value), do: labels([value])

  @spec labels([binary() | atom() | integer()]) :: [atom()]
  defp labels(_), do: [:known]
end
