defmodule ExpanderCase.Predicates do
  def structure(x, name), do: {is_struct(x, Date), is_struct(x, name)}
  def exception(x, name), do: {is_exception(x), is_exception(x, ArgumentError), is_exception(x, name)}

  def classify(x, name) when is_exception(x, name), do: :named_error
  def classify(x, _) when is_exception(x), do: :other_error
  def classify(x, name) when is_struct(x, name), do: :named
  def classify(x, _) when is_struct(x, Date), do: :date
  def classify(_, _), do: :other
end
