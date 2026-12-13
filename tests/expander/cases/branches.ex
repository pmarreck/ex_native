# Constructs of -> clauses: case, cond, receive and fn, each numbered after
# its clauses, whose variables do not outlive them.
defmodule ExpanderCase.Branches do
  def cases(x) do
    y = 1

    result =
      case x do
        {:ok, y} when y > 0 -> y
        {:error, _} = e -> e
        z -> z
      end

    {result, y}
  end

  def conds(x) do
    cond do
      x > 10 -> :big
      x > 0 -> :small
      true -> :other
    end
  end

  def receives do
    receive do
      {:msg, m} -> m
      other when is_atom(other) when is_integer(other) -> other
    after
      0 -> :timeout
    end
  end

  def waits(timeout) do
    receive do
    after
      timeout -> :waited
    end
  end

  def funs(list) do
    double = fn x -> x * 2 end

    pick = fn
      {a, _} when a > 0 -> a
      {_, b} -> b
    end

    {double.(1), pick.({1, 2}), list}
  end

  def nested(x) do
    case x do
      n -> fn m -> case m do k -> {n, k} end end
    end
  end
end
