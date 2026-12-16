defmodule ExpanderCase.Red do
  defstruct [:value]
end

defmodule ExpanderCase.Blue do
  defstruct [:value]
end

alias ExpanderCase.{Red, Blue}

defimpl String.Chars, for: [Red, Blue] do
  def to_string(term), do: term.value
  def identity, do: {@for, @protocol, __MODULE__, __ENV__.context_modules}
end

defimpl List.Chars, for: Red do
  def to_charlist(term), do: String.to_charlist(term.value)
end

defimpl Inspect, for: Blue do
  def inspect(_term, _opts), do: "blue"
end

defmodule ExpanderCase.After do
  def context, do: __ENV__.context_modules
end
