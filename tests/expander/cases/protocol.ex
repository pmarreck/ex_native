defmodule Impl.Subject do
  defstruct [:label]
end
alias Impl.Subject, as: Example
defimpl String.Chars, for: Example do
  def to_string(%Example{label: label}), do: label
  def identifying(), do: {@for, @protocol, __MODULE__}
  @spec echo(binary()) :: binary()
  def echo(label), do: label
end
