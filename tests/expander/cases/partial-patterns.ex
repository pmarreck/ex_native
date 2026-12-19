defmodule ExpanderCase.PartialPatterns do
  def digit(1), do: :one
  def digit(1), do: :uno
  def digit(2), do: :two
  def atom(:first), do: 1
  def atom(:second), do: 2
  def atom(:first), do: 3
  def pair({:ok, x}), do: x
  def pair({:ok, y}), do: y
  def heads([h | _]), do: h
  def heads([_ | t]), do: t
  def names(%{key: x}), do: x
  def names(%{key: _}), do: :ok
  def bip(:ok, _), do: 1
  def bip(:ok, _), do: 2
  def strings("abc"), do: 0
  def strings("abc"), do: 1
  def bytes(<<a, b>>), do: a + b
  def bytes(<<a, b>>), do: a - b
  def guard(x) when is_atom(x), do: x
  def guard(y) when is_atom(y), do: y
  def noncontiguous(:a), do: 1
  def noncontiguous(x) when is_number(x), do: x
  def noncontiguous(:a), do: 3
  def nested(%{a: _}), do: 1
  def nested(%{a: _, b: _}), do: 2
  def nested(%{a: 3}), do: 3
  def maps(1), do: 1
  def maps(%{a: _}), do: 2
  def maps(%{b: _}), do: 3
  def maps(%{a: _}), do: 4
  def digits(-23), do: :negative
  def digits(-23), do: :also_negative
  def exact({x,x}), do: x
  def exact({y,y}), do: y
  def exact({_,_}), do: :pair
  def exact({:left,:right}), do: :another_pair
  def sequence({:ok, _}), do: 1
  def sequence({:ok, 1}), do: 2
  def sequence({:ok, 2}), do: 3
  defmacro same(1), do: :once
  defmacro same(1), do: :twice
  def nested(fun) do
    try do
      fun.()
    rescue
      RuntimeError -> :specific
      _ -> :rescued
      ArithmeticError -> :shadowed
    catch
      :throw, value -> value
      :error, reason -> reason
    end
  end

  def catching(fun) do
    try do
      fun.()
    catch
      value -> value
      :exit, _ -> :bye
      :throw, :again -> :again
      :exit, :reason -> :reason
    end
  end

  def selective(fun) do
    try do
      fun.()
    rescue
      RuntimeError -> :one
      RuntimeError -> :two
    catch
      :error, :badarith -> :other
    end
  end

  def blocked(fun) do
    try do
      fun.()
    rescue
      _ -> :rescued
    catch
      :exit, _ -> :bye
      :error, _ -> :error
    end
  end
  def clauses(x) do
    case x do
      :a -> 1
      :a -> 2
      _ -> 3
    end
  end
  def make do
    fn
      {:ok, _} -> 1
      {:ok, _} -> 2
    end
  end
  def wait do
    receive do
      :two -> 1
      :two -> 2
    end
  end
end
