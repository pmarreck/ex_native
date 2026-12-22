defmodule TypeCoverage do
  def f(:ok, 1), do: :ok
  def f(:ok, 1), do: :again
  def g([], _), do: :empty
  def g([], :ok), do: :hidden
  def g([_], _), do: :one
  def g([_, _], _), do: :two
  def guarded(x) when is_integer(x), do: :integer
  def guarded(4), do: :four
  def guarded(:other), do: :other
  def guarded(:other), do: :again
  defmacro mac(:ok), do: :first
  defmacro mac(:ok), do: :second
  def nested(x) do
    case x do
      :a -> :one
      :b -> :two
      :a -> :again
      _ -> :wild
    end
  end
end

defmodule TypeGuardOrder do
  def after_list(x) when is_atom(x), do: x
  def after_list(:ok), do: :covered
  def next_slot(_, x) when is_atom(x), do: x
  def next_slot(_, :ok), do: :covered
  def split([h | _]), do: h
  def untouched(x) when is_atom(x), do: x
  def untouched(:ok), do: :covered
end
