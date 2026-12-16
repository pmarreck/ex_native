# Structs with required keys: a list of keys in an order of their own, one
# key alone, an empty list, which requires none, the attribute set after
# defstruct, which Elixir warns of as unused, and structs built with
# their required keys in the module and in a later one, and matched.
defmodule ExpanderCase.EnforceKeys.Pair do
  @enforce_keys [:second, :first]
  defstruct [:first, :second, label: "pair"]
  def make(a, b), do: %ExpanderCase.EnforceKeys.Pair{first: a, second: b}
  def first(%ExpanderCase.EnforceKeys.Pair{first: first}), do: first
end

defmodule ExpanderCase.EnforceKeys.Host do
  @enforce_keys :host
  defstruct host: nil, data: %{value: 42}
end

defmodule ExpanderCase.EnforceKeys.None do
  @enforce_keys []
  defstruct [:a]
  def make, do: %ExpanderCase.EnforceKeys.None{}
end

defmodule ExpanderCase.EnforceKeys.After do
  defstruct [:a]
  @enforce_keys [:a]
end

defmodule ExpanderCase.EnforceKeys.User do
  alias ExpanderCase.EnforceKeys.Host
  def host(name), do: %Host{host: name}
  def data(%Host{data: data}), do: data
end
