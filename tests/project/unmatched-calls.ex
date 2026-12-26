# Calls that no clause matches, and what a handler then does. The error keeps
# the arguments for a report, and the handler must not see a difference.
defmodule UnmatchedCalls do
  def run do
    IO.inspect(rescued(2, "text"))
    IO.inspect(bound(3, {1, "a"}))
    IO.inspect(many(4, [1, 2]))
    IO.inspect(twice(5, [3]))
    IO.inspect(guarded(6, "text"))
    IO.inspect(outer(2, [1]))
    IO.inspect(kinds(7, {1, "a"}))
    IO.inspect(kinds(1, {1, "a"}))
    IO.inspect(thrown(8))
    IO.inspect(thrown(2))
    IO.inspect(both(9, "x"))
    IO.inspect(kept(10, [3, 4]))
    IO.inspect(long(11, String.duplicate("ab", 100_000)))
    IO.inspect(long(12, Integer.pow(3, 200)))
    IO.inspect(map_size(updated(50, Map.new(1..100, fn n -> {n, n} end))))
  end

  # Nothing reaches a report here.
  def only_rescued do
    IO.inspect(rescued(2, "text"))
    IO.inspect(bound(3, {1, "a"}))
  end

  def only_one(1, _value), do: :one

  def rescued(n, value) do
    only_one(n, value)
  rescue
    FunctionClauseError -> {:rescued, value}
  end

  def bound(n, value) do
    only_one(n, value)
  rescue
    error in FunctionClauseError -> {error.function, error.arity, value}
  end

  def many(n, value) do
    only_one(n, value)
  rescue
    _ in [ArithmeticError, FunctionClauseError] -> value
  end

  # The body of the handler fails in the same way.
  def twice(n, value) do
    try do
      only_one(n, value)
    rescue
      FunctionClauseError -> only_one(n + 1, [n | value])
    end
  rescue
    FunctionClauseError -> :second
  end

  def guarded(n, value) do
    only_one(n, value)
  catch
    :error, reason when reason == :function_clause and n > 1 -> {reason, value}
  end

  # The guard of the inner handler does not hold, so the outer one gets it.
  def outer(n, value) do
    try do
      only_one(n, value)
    catch
      :error, reason when reason == :function_clause and n > 5 -> {:inner, value}
    end
  catch
    :error, reason -> {:outer, reason, value}
  end

  def kinds(n, value) do
    only_one(n, value)
  catch
    kind, reason -> {kind, reason, value}
  end

  def thrown(n) do
    if n > 3, do: throw({:ball, n}), else: only_one(n, 0)
  catch
    :throw, value -> {:thrown, value}
    :error, _ -> :error
  end

  def both(n, value) do
    only_one(n, value)
  rescue
    ArithmeticError -> :arithmetic
  catch
    :error, :function_clause -> {:both, value}
  end

  def kept(n, value) do
    reasons = Enum.map(1..3, fn i -> kinds(n + i, [i | value]) end)
    {length(reasons), hd(reasons)}
  end

  def long(n, value) do
    only_one(n, value)
  rescue
    FunctionClauseError -> value == value
  end

  # The handler changes the value that the failed call had.
  def updated(0, map), do: map

  def updated(n, map) do
    next =
      try do
        only_one(n + 1, map)
        map
      rescue
        FunctionClauseError -> Map.put(map, n, 0)
      end

    updated(n - 1, next)
  end
end
