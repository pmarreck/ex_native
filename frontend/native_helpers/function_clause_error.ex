defmodule ExNative.Std.FunctionClauseError do
  @moduledoc false

  def message(%{function: nil}), do: "no function clause matches"

  def message(%{module: module, function: function, arity: arity, args: nil}) when is_integer(arity) do
    Exception.message(%FunctionClauseError{module: module, function: function, arity: arity})
  end
end
