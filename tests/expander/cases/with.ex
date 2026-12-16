# with: clauses that match and bind, a guard, a bare match, do and else,
# the keyword form, a with inside another, a variable a clause binds and
# nothing reads, which Elixir warns of as unused, and an else that can never
# match because every clause binds a variable alone, which Elixir warns of.
defmodule ExpanderCase.With do
  def basic(map) do
    with {:ok, a} <- Map.fetch(map, :a),
         b when is_integer(b) <- Map.get(map, :b),
         c = a + b,
         :ok <- check(c) do
      {a, b, c}
    else
      :error -> :missing
      {:error, reason} -> reason
      other -> other
    end
  end

  def short(x), do: with({:ok, y} <- x, do: y)

  def nested(x) do
    with {:ok, y} <- x,
         {:ok, z} <- with({:ok, w} <- y, do: w) do
      z
    end
  end

  # The do block shadows an alias. The else clause sees the outer one.
  def alias_scope(x) do
    alias Outer.Value, as: Selected

    with :ok <- x do
      alias Inner.Value, as: Selected
      Selected
    else
      _ -> Selected
    end
  end

  def always(x) do
    with y <- x do
      y
    else
      _ -> :never
    end
  end

  # A variable a clause binds and nothing reads is unused.
  def unused(x) do
    with {:ok, value} <- x, do: :ok
  end

  defp check(c) when c > 0, do: :ok
  defp check(_), do: {:error, :negative}
end
