defmodule ExpanderCase.KernelValues do
  def chain(input, callback), do: input |> tap(callback) |> then(&{:ok, &1})
  def apply_to(input, callback), do: then(input, callback)
  def characters(term), do: {to_charlist(term), to_charlist("aé")}
  def predicate(term), do: {is_nil(term), is_non_struct_map(term)}
  def classify(term) when is_non_struct_map(term), do: :plain
  def classify(term) when is_nil(term), do: :nil
  def classify(_), do: :other
  def whole, do: ..
end
