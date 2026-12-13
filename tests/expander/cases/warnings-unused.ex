# Unused variables, warned of as Elixir's expansion finds them: at the end
# of a definition's body, and at the end of each clause of case, cond, fn,
# receive and try and of a comprehension, where a variable defined before
# the clause and read in it counts as read.
defmodule ExpanderCase.WarningsUnused do
  def arguments(unread, read, _ignored), do: read

  def locals(x) do
    later = x + 1
    earlier = x + 2
    x
  end

  def overridden(a) do
    a = a + 1
    :ok
  end

  def read_in_clause(x) do
    y = 1

    case x do
      {first, second} -> {first, y}
      _ -> :none
    end
  end

  def pinned(x) do
    case 1 do
      ^x -> :same
      other -> :other
    end
  end

  def anonymous(list) do
    Enum.map(list, fn element -> 1 end)
  end

  def comprehension(list) do
    for item <- list, do: :item
  end

  def reduce(list) do
    for item <- list, reduce: 0 do
      acc -> acc + 1
    end
  end

  def conditions(x) do
    cond do
      (found = x) > 1 -> :big
      true -> :small
    end
  end

  def trying(x) do
    try do
      value = x * 2
      :ok
    rescue
      error -> :error
    after
      cleanup = :done
    end
  end

  def receiving do
    receive do
      {:message, payload} -> :got
    after
      0 -> :none
    end
  end

  def compiler_name do
    __MODULE_NAME__ = 1
    :ok
  end

  def nested(x) do
    case x do
      {:a, inner} ->
        case inner do
          deeper -> x
        end

      _ ->
        x
    end
  end
end
