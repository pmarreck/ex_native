# Guards Elixir warns of as it expands a clause's head: a list's length
# compared with 0 by == or by >, in a case and in an anonymous function,
# each guard of several, and one whose list is a call. A definition's
# guards, the other operators and 0 on the left are not warned of.
defmodule ExpanderCase.WarningsGuards do
  def classify(x) do
    case x do
      list when length(list) == 0 -> :empty
      list when length(list) > 0 -> :full
      {a, b} when length(a) > 0 when length(b) == 0 -> :pair
      [first | _] when length(hd(first)) > 0 -> :nested
      _ -> :other
    end
  end

  def matcher, do: fn list when length(list) == 0 -> list end

  def quiet(list) when length(list) == 0, do: list

  def others(x) do
    case x do
      list when 0 == length(list) -> :left
      list when length(list) >= 1 -> :at_least
      list when length(list) === 0 -> :strict
      _ -> :other
    end
  end
end
